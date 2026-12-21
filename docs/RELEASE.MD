# GitHub releases (repo + Windows/Linux CI + updater)

This guide covers, in order: (1) how to prepare the GitHub repository for a new owner or a fork,
(2) how to publish a release, (3) how CI builds the Windows executable, (4) how the (signed) updater
consumes releases. For the update mechanism itself see [docs/UPDATER.MD](UPDATER.MD).

Current state: the repository exists (`necos98/cli-companion`) and `updater.config.json` already
points to it; section 1 is only for those starting from scratch (new owner or fork).

## Prerequisites

- `git` and the [GitHub CLI](https://cli.github.com/) installed;
- `gh auth login` (or `gh auth status`) with an account that can create repositories;
- locally: Node LTS + stable Rust (the same as CI).

## 1. New owner or fork

Run all commands from the repository root (PowerShell). Replace `OWNER` with your GitHub username.

```powershell
# Create the repo under your account, link the remote (no force-push),
# and publish the main branch.
gh repo create OWNER/cli-companion --public --source=. --remote=origin --push
```

Verify: `gh repo view OWNER/cli-companion --web`.

WARNING — the order matters: `updater.config.json` is compiled **into** the Rust binary
(`include_str!`), so the release binary must be compiled AFTER setting the real owner
(`"owner": "OWNER", "repo": "cli-companion"`):

```powershell
git add updater.config.json
git commit -m "updater: set GitHub owner"
git push
```

You also need the two GitHub secrets `TAURI_SIGNING_PRIVATE_KEY` and
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (see [docs/UPDATER.MD](UPDATER.MD)): the private key must never
be committed.

## 2. Publishing a release

```powershell
# align the version (package.json, Cargo.toml, and lockfiles in one go) and tag:
npm run bump -- X.Y.Z
git add -A
git commit -m "vX.Y.Z"
git tag vX.Y.Z
git push
git push origin vX.Y.Z
```

Pushing the tag starts CI, which builds, signs, and automatically creates the Release with the
signed installer, `latest.json`, and checksums. Track progress with `gh run watch` or in the Actions
tab.

The `tag_name` must match the version in the files (a leading `v` is optional for the updater, but
CI only creates the Release on `v*` tags).

### From the GitHub website

The commit produced by `npm run bump` must already be on `main`. Then, from *Releases* › *Draft a new
release*, choose a new `vX.Y.Z` tag targeting `main` and publish the Release (with *Generate release
notes*). Publishing creates the tag, the tag starts CI, and CI adds the files to the existing
Release. For a few minutes the Release has no files and the updater can't find `latest.json`.

## 3. What CI does (`.github/workflows/build-windows.yml`)

The Linux job uses Ubuntu 24.04 and checks the binary and Debian package version. It publishes the
`.deb`, a `.tar.gz` archive of the x86-64 binary, and the SHA-256 checksums. The archive requires
GTK 3 and WebKitGTK 4.1. Linux updates are manual. The publish job waits for both builds and creates
a single release on the tag.

The Windows job uses `windows-latest` and follows these steps:

0. Rust cache (`Swatinem/rust-cache`, `shared-key: release`): tag builds restore it but don't save it
   (`save-if` only on `main`). Tag-run caches aren't visible to other tags, so the cache is warmed by
   `.github/workflows/cache-rust-main.yml` (push on `main` touching
   `Cargo.toml`/`Cargo.lock`/workflow, or manual run): it only does `cargo build --release` with a
   placeholder dist, no Release and no artifacts;
1. `npm ci` + `npm test` (`node --test tests/*.test.mjs`);
2. `npx tauri build --ci` with the signing secrets → first `npm run build` (`tsc && vite build`),
   then the Rust backend in release + NSIS bundle (`targets=["nsis"]`; NSIS is downloaded by
   tauri-bundler automatically, no more WiX/MSI) and `<setup>.exe.sig`;
3. generates `latest.json` (the updater plugin manifest, UTF-8 without BOM; fails if the signature
   is missing);
4. generates `<asset>.sha256` (single hash) for the exe and the setup;
5. uploads exe + setup + `.sig` + `latest.json` + checksums as CI artifacts;
6. **only on `v*` tags**: `gh release create` with the same files.

Assets published in every Release:

| Asset | Notes |
|---|---|
| `cli-companion_<ver>_x64-setup.exe` | NSIS installer (the one the updater downloads) |
| `cli-companion_<ver>_x64-setup.exe.sig` | minisign signature of the installer |
| `latest.json` | Manifest read by `tauri-plugin-updater` |
| `cli-companion.exe` | Portable executable (fallback) |
| `<asset>.sha256` | Checksum for manual downloads (not used by the updater) |

## 4. How the updater consumes releases

GUI flow (`tauri-plugin-updater`, `UpdateCheck.tsx`):

1. `check()` downloads
   `https://github.com/necos98/cli-companion/releases/latest/download/latest.json`
   (endpoint in `src-tauri/tauri.conf.json`) and compares `version` with the installed one;
2. if it's newer, `downloadAndInstall` downloads the NSIS setup and verifies the signature with the
   `pubkey` in `tauri.conf.json` (a bad signature = update rejected);
3. the installer starts in `passive` mode, the app closes and reopens itself. The MCP servers of
   open agent sessions are restarted.

The `--check-update` CLI (`src-tauri/src/updater.rs`) only does a lightweight check on
`releases/latest` via curl, downloading nothing.

Useful commands without the GUI:

```powershell
cargo run -p cli-companion -- --check-update   # exit 0 ok / 2 available / 1 error
cargo run -p cli-companion -- --check-update --json
```

## 5. Release notes

CI creates the Release with `--generate-notes` (a list of commits/PRs); hand-written notes are added
afterwards with `gh release edit vX.Y.Z --notes-file <file>`. The changes to report are written
below, per version, before the tag.

### v0.32.0 (in preparation): a leaner app

- **Removed features.** Agents HUB (channels, threads, and secretaries), connectors (Gmail,
  Telegram), and the Office view are gone. Worker questions remain: they are answered in the
  worker's session terminal.
- **Data is not lost.** On first launch `hub_settings.json`, `connectors.json`, the files in
  `threads/` and those in `connector_state/` are copied into a dated backup **next to the original**,
  in the same folder, named `<file>.bak-<YYYYMMDD-HHMMSSmmm>` (UTC, e.g.
  `hub_settings.json.bak-20261216-093000000`); then the original is deleted. The data folder is
  `%APPDATA%\cli-companion` on Windows, `~/.local/share/cli-companion` on Linux. Threads can't be
  exported or reopened: the backup is only for those who want to read them by hand.
- **Deleted without backup.** Thread attachments (the `hub_attachments` folder), bot images, and the
  session name pool (the Bots remain).
- **Keychain.** The secretaries' API key and the connector secrets (Gmail and Telegram tokens) are
  removed from the system keychain. On Linux, the first time, an unlock prompt may appear: if you
  cancel it the app starts anyway and retries on the next launch. Once cleaned, the app creates the
  empty `legacy_secrets_removed` file in the data folder and no longer touches the keychain.
- **No return to 0.31.** Downgrade is unsupported: 0.31 would find the HUB and the connectors empty.
- **Manual cleanup.** The `threads` and `connector_state` folders remain with only the `.bak-…`
  files; when no longer needed they can be deleted by hand, along with the other `*.bak-…` files of
  the HUB and the connectors.

### v0.21.0: agent Bots

- **From presets to Bots.** Task Intake, Project Setup, and Skill Wizard are no longer agent presets
  with their own quick launches but **Bots** (`Intake`, `Setup`, `Skill Wizard`), plus the `General`
  Bot for work without specialisation. Each Bot has a purpose, an agent, a model, an effort, and a
  skill and is managed from Settings › General › Bots; every board task names a Bot (snapshot taken
  on acceptance).
- **Automatic migration.** The default launches (global and per-workspace) and the pending settings
  proposals that pointed at the old presets move to the corresponding Bot on first launch. The
  `@agent` entries become **derived Bots** (e.g. "Intake (OpenCode)"), created once.
- **Effort only on Claude Code.** The model effort level (`low` … `max`) applies only to agents that
  declare it, today Claude Code; on the others it's ignored with a note.
- **Downgrade risk.** Going back to an earlier version, the migrated `bots.json`, `workspaces.json`,
  and `launch_settings.json` look newer than that version knows: they're set aside (renamed
  `*.bak-<timestamp>`, never deleted) and the app restarts with default settings. The data is
  recovered by restoring the file from the backup, but the Bots created and the launches chosen
  after the update aren't readable by the old version.

### v0.22.0: Bot task kinds

- **A Bot per task kind.** Every Bot has the **Task kinds** it can run (Work, Review, Planning;
  none = interactive terminals only), editable from Settings › Bots. A task can only have a Bot that
  runs its kind: proposals, acceptance, creation, and Bot/kind changes verify this and never fall
  back to `General`.
- **Reviewer and Planner Bots.** Two new default Bots, `Reviewer` (review) and `Planner` (planning,
  `strong` tier, `high` effort). `General` runs the work; Intake, Setup, and Skill Wizard remain
  interactive-only.
- **Automatic migration.** Existing Bots (derived and user-created) receive all the kinds, so
  nothing changes; Reviewer and Planner are added once (a deleted Bot doesn't come back, a taken name
  becomes "Reviewer 2"). `bots.json` moves to version 3: an earlier version of the app sets it aside
  as `bots.json.bak-<timestamp>`.
- **HUB secretaries.** They see only the Bots that can plan; without a Bot with Planning enabled they
  can't open plannings.
- **Task badges.** Review, Planning, verdict, E2E, Bot, and Agent: the map is in `docs/BOARD.MD`,
  "Task badges".

### v0.22.0: the default pool (questions and bugs)

- **Questions about the code.** You can ask the Coordinator "where is the theme set?": it opens a
  read-only planning task with the new **Quick Answer** Bot (`standard` tier, `low` effort, skill
  `code-answer`), which answers without proposing anything. The thread receives "Answer: <title>"
  with the full answer; the task detail shows the "Answer" badge.
- **Bug Fixer Bot.** New Bot for bug fixes (skill `bug-fix`: reproduce, add a regression test, fix
  the cause). It's `strong`/`high`: the average cost of a bug rises compared to `General` with the
  workspace model; it's adjusted in Settings › General › Bots.
- **Coordinator as the entry point.** It routes requests: work status from the board, questions to
  the Bot that answers, changes to the Bot that plans, queue management handed off to a secretary
  that operates it. The Analyst no longer interviews someone who just asks a question.
- **Who already has the files.** `bots.json` moves to version 5: Quick Answer and Bug Fixer are
  created **once** (a deleted Bot doesn't come back, a taken name becomes "Quick Answer 2"); the
  `task` of `General` and `Planner` changes only if it was still the preset text. An earlier version
  of the app sets the file aside as `bots.json.bak-<timestamp>`.
- **Secretary prompts don't update themselves.** Already-saved Coordinator and Analyst keep the old
  prompt: the secretary's row and editor show "An updated version is available: Restore default".
  Restoring brings prompt and tools back to the preset and loses any manual edits.
- **Plugin skills.** `code-answer` and `bug-fix`, and the worker skills for the Bots to come
  (`code-research`, `test-qa`, `docs-writer`, `safe-refactor`, `git-ops`, `release-prep`), arrive with
  the agent package update, Claude Code and OpenCode (readiness "to update" until you update it).

### v0.22.0: Bots for research, testing, documentation, and refactoring

- **Four new Bots, on.** **Researcher** (planning, `strong`/`high`, skill `code-research`) answers a
  technical question with a report on options, feasibility, risks, and effort, and proposes tasks
  only if asked; **Test Writer** (`standard`/`medium`, `test-qa`) adds or improves tests; **Docs
  Writer** (`standard`/`medium`, `docs-writer`) writes documentation for the stated reader;
  **Refactorer** (`strong`/`high`, `safe-refactor`) restructures code without changing its
  behaviour. The secretary sees Researcher among the planning Bots; the planner and Intake choose the
  others by their purpose.
- **Cost.** Researcher and Refactorer are `strong`/`high`: a research costs more than a Quick Answer
  question and a refactor more than `General` with the workspace model. They're adjusted or turned
  off in Settings › General › Bots.
- **Who already has the files.** `bots.json` moves to version 6: the four Bots are created **once**
  at the end of the list (a deleted Bot doesn't come back, a taken name becomes "Test Writer 2"; a
  secretary named `researcher` makes the Bot "Researcher 2"). An earlier version of the app sets the
  file aside as `bots.json.bak-<timestamp>`.
- **Plugin skills.** The four skills are already in the agent package: if readiness is "to update",
  updating the package makes them available.

### v0.22.0: Git Operator and Release Bots, off

- **Two new Bots, off by default.** **Git Operator** (`strong`/`medium`, skill `git-ops`) does the
  git maintenance asked by the user (branch cleanup, conflicts, reverting a change) without ever
  rewriting shared history or force-pushing; **Release** (`strong`/`high`, `release-prep`) prepares
  version bump, changelog, and release notes and never publishes, creates remote tags, or deploys
  without the user's explicit confirmation.
- **Why off.** They're the only Bots with effects outside the delivery flow: Git Operator touches
  the shared repository (branches, history), Release leads to irreversible publications and deploys
  that depend on the project. Off, the secretary doesn't see them and the board rejects them; if a
  request needs one, the planner proposes nothing and asks to enable the Bot it names.
- **How to enable them.** Settings › General › Bots, Bot editor, the "Active" checkbox. For Release
  it's best to first document the release commands in the repository (without them, the skill closes
  the task as failed asking to write them) or give it a user skill with those commands.
- **Who already has the files.** `bots.json` moves to version 7: the two Bots are created **once**,
  off, at the end of the list (a deleted Bot doesn't come back, a taken name becomes "Git Operator
  2"; a secretary named `release` makes the Bot "Release 2"). "Restore missing defaults" recreates
  them off; "Restore default" doesn't change the enabled state of an existing Bot. An earlier
  version of the app sets the file aside as `bots.json.bak-<timestamp>`.
- **Plugin skills.** `git-ops` and `release-prep` are already in the agent package.

### v0.22.1: formatted Telegram and a leaner HUB panel

- **Telegram with formatting.** The markdown of model answers reaches Telegram formatted (bold,
  italic, code, links, quotes, lists, tables as a code block) instead of with visible asterisks; the
  app's plain text arrives as before. Long messages stay split into at most 3 parts, measured on the
  visible text, and the formatting continues across parts. If Telegram rejects a part because of the
  formatting, the same part is resent once in plain text.
- **Leaner thread panel.** In the Agents HUB, the Task section of the panel to the right of the
  thread shows only running and queued tasks; done or failed ones no longer appear (without active
  tasks: "No running or queued tasks").
- **CI on Node 24.** The `checkout`, `setup-node`, and `upload-artifact` GitHub actions move to v7,
  which runs on Node 24. Nothing changes for app users.

### v0.25.0: workspace folder change and Project Setup with Lampo

- **Changing a workspace's folder.** In the workspace's "⋯" menu, "Change folder…" links the
  workspace to another folder, even switching from Windows to WSL or vice versa, keeping settings,
  launches, and tasks. The new location is verified as when adding a workspace and can't be another
  workspace's. It's refused while a task is running or still has a worktree (its path points at the
  old folder). Changing environment resets the shell to the default. No files are moved and already
  open tabs stay where they are.
- **Project Setup recognises Lampo projects.** On a Windows workspace, for a PHP repository
  registered in [Lampo](https://github.com/necos98/lampo), Project Setup proposes
  `lampo.exe worktree up`/`worktree down` in the `setup` and `cleanup` commands: every worktree
  becomes a preview site and is removed at task end. With parallel delivery and tasks touching the
  schema it asks whether to use the shared database or one per worktree (`fresh` or `clone:<db>`),
  warning that the copied `.env` still points at the parent project's database.
- **Command variables in the right syntax.** Project Setup writes the `setup` and `cleanup` command
  variables in the workspace shell's syntax: `%WORKTREE%` with `shell: cmd` (Windows), `$WORKTREE`
  with `shell: sh` (WSL, Linux, macOS). The MCP instructions state the real system and shell
  (`Proj (linux, /home/u/p, shell: sh)`); `kind` in `workspaces.json` stays `windows` for the local
  target.
- **Who already has the settings.** Nothing to migrate: the settings files don't change. The updated
  `project-setup` skill arrives with the agent package update, Claude Code and OpenCode (readiness
  "to update" until you update it); already-proposed or saved configurations stay as they are.

### v0.26.0: goals and Headroom

- **Goals above tasks.** Proposals can be born inside a **goal**: an objective with its own
  `goal/<id>` branch per repository, from which the task worktrees start and into which they're
  integrated with a fast-forward. The board shows the goal's phase and round, the "Needs you"
  section, the goal filter, and the detail with a log of decisions and notes. The design is in
  `docs/GOALS.MD`.
- **Goal delivery.** A ready goal is delivered onto the base as a single batch with the "Deliver"
  button (or by itself with automatic delivery): a delivery task realigns, re-runs verification,
  applies the workspace mode (PR, local fast-forward, or push), and closes the goal with the final
  report and a "Goal delivered" notification.
- **Automatic correction with a cap.** For each goal you can choose how many rounds (0–3, default 0)
  of reviewer-proposed corrections the app accepts on its own; beyond the cap the goal waits for the
  user.
- **Collected follow-ups.** On goal close, the report follow-ups and the review findings are
  collected into the goal; from "Needs you" they're discarded or sent to Intake.
- **Why a task failed.** Failed tasks show the reason (worker failed, exited, stopped, interrupted,
  start failed) and queued tasks blocked by a failed task say so with "blocked by". Workers receive
  the dependency reports and the goal context in `get_task`.
- **Headroom (Windows only, Claude Code only).** In Settings › Integrations you enable
  [Headroom](https://github.com/headroomlabs-ai/headroom): workers, Bots, and integrated Claude Code
  launches on Windows go through the local proxy (default port 8787) with `ANTHROPIC_BASE_URL`. With
  the proxy off or `ANTHROPIC_BASE_URL` already set the session starts direct with a warning. The
  dashboard opens in a dedicated window from the worlds bar or the sidebar footer. WSL and OpenCode
  remain excluded.
- **Who already has the files.** Board files move to schema version 3 (the goals list is added,
  nothing to do). An earlier version of the app sets them aside as `*.bak-<timestamp>`: the tasks
  created after the update aren't readable by that version. The updated skills (`task-intake` and the
  others of the flow) arrive with the agent package update (readiness "to update" until you update
  it).

### v0.26.1: Headroom proxy autostart and goals following delivery

- **The Headroom proxy starts by itself.** With Headroom active and "Start the proxy automatically"
  on (default), the app launches `headroom proxy` on the chosen port at startup and when the
  integration is enabled; the executable can be set by hand if it's not in the `PATH`. Output goes to
  `logs/headroom-proxy.log`. The proxy takes about a minute to answer: the card shows "Proxy
  starting…", workers wait for it up to 120 s, interactive terminals opened meanwhile start direct
  with a warning and use it from the next session. The app stops the proxy it started when it closes
  or when the integration is disabled; a proxy started by hand or by others is never touched.
- **Goals follow the delivery configuration.** With `parallel: false` (and always with commit and
  push modes) a new goal works in place: its tasks start one at a time on the current branch and
  deliver immediately with the workspace mode, without `goal/` branches or worktrees; the goal closes
  as soon as it's ready, without "Deliver". With worktrees active, the v0.26.0 behaviour remains.
  Existing goals don't change.

### v0.27.0: Pi integration

- **Pi as a third coding agent.** Pi (pi coding agent, 1.x only) is enabled in **Settings → General →
  Integrations** and installed from the environment's row. The package is an extension in
  `extensions/cli-companion-notify/` inside the agent's folder (`PI_CODING_AGENT_DIR` or
  `~/.pi/agent`): no Pi configuration file is touched, and a `pi` launched outside cli-companion
  works as before.
- **What works with Pi**: end-of-turn and question notifications, MCP server, preset skills, session
  resume (`--session`), workers and Bots, session usage. Models are written `provider/model`; effort
  becomes `--thinking`.
- **Pi has no permissions.** Workers in Plan mode only have the read tools
  (`--tools read,grep,find,ls`, plus the MCP ones); in the other modes they work without prompts.
  Plan limits aren't shown.

### v0.28.0: goals removed, Pi through Headroom

- **Goals are gone.** Goals, `goal/` branches, delivery tasks, and the "Deliver" button disappear,
  along with round-based automatic correction and close follow-ups, and the goal filter, grouping,
  detail, and related "Needs you" entries. Intake proposals are again plain tasks with their
  dependencies. The failure reason, the "blocked by", and the passing of dependency reports to
  dependent tasks remain.
- **Existing boards.** On first launch the board moves to schema 4: goals and delivery tasks are
  removed, the tasks that were in a goal remain as normal tasks with their state. A worktree left on
  a `goal/<id>` branch is removed, but the branch is never deleted: if it contained integrated,
  undelivered work, it's still there. Better to update with no goals in progress.
- **Pi goes through the Headroom proxy.** With Headroom active, Pi's extension redirects to the proxy
  the Anthropic providers and the OpenAI-compatible ones whose `baseUrl` matches the **OpenAI
  upstream** (a new field of the Headroom settings, e.g. `https://api.deepseek.com`). Claude Code
  continues with `ANTHROPIC_BASE_URL`; OpenCode starts direct.

### v0.28.1: Headroom no longer compresses cli-companion tools

- **End of the "I didn't read the task" loop.** The Headroom proxy compressed the result of
  `get_task`: the model recovered it, the proxy recompressed it on the next request, and the model
  again believed it hadn't read the task, apologised, and restarted. Now the app starts the proxy
  with `--protect-tool-results`, which excludes from compression all the cli-companion MCP tools for
  every agent (Claude Code, Pi, OpenCode). Headroom side effect: even old Read/Grep/Edit results stay
  whole, so a little less is saved but the context is reliable.
- **Proxies started outside the app.** A proxy started by hand, or left orphaned after a crash,
  doesn't receive the option: stop it (the app starts a new one) or start it with
  `HEADROOM_PROTECT_TOOL_RESULTS=*cli-companion*`.

### v0.31.1 — Codex CLI and Linux

- Codex CLI for terminals, Bots, and workers, with a dedicated profile, MCP, skills, notifications,
  and resume. [Configuration and limits](../README.md#codex-cli).
- The status bar shows Codex's 5-hour and weekly limits when the plan reports them.
- Linux x86-64 packages for manual installation and a Windows x64 installer with signed updates.
- The Project view and the Project Manager Bot connect goals and board tasks.

### v0.31.2 — the Codex profile stays installed

- Codex saves model, approved hooks, trusted projects, and approved tools in the
  `cli-companion.config.toml` profile. The app treated it as not installed and reinstallation
  refused it with "already exists or was modified". Now installation and update rewrite only the
  `cli-companion` MCP server and its hooks, leaving the rest; already-approved hooks stay approved if
  the executable doesn't change. No need to move the existing profile: just update the app.

### v1.1.0 — standby, global queue, project icons, defaults and sounds

- **Task standby (#6)** lets you hold a queued task, accept a proposal on standby or retry a failed
  task on standby. Release adds it to the back of the queue.
- **Global queue (#9)** adds a shared concurrency limit in Settings → App → Hours. Reorder tasks
  on Home by dragging, moving to the top or pressing Alt+↑/↓. Per-project queues remain the default.
- **Project icons (#8)** appear in the sidebar and workspace header. Lookup stays inside the project.
- **New workspace defaults (#7)** for delivery and worker permissions apply only to future workspaces.
- **Custom sounds (#10)** replace either notification with an audio file or microphone recording
  of up to eight seconds under Settings → App → General → Sounds.
- **Storage compatibility** — board schema 6 adds standby and global rank. Older versions set newer
  boards aside. Downgrading is unsupported.

### v1.2.0 — chat drafts, reasoning controls and usage

> [!WARNING]
> New manual Codex sessions start with full access. Codex can execute commands without approval prompts or sandbox restrictions. Use this mode only in trusted workspaces. Automated workers keep their configured permission policy.

- Compose a prompt, attach files and choose a model and reasoning level before the agent starts. The first send launches the session.
- The New Session menu is shorter and reasoning levels have a separate selector.
- Click the context ring to see capacity, usage, remaining context and input/output tokens where the provider reports them.
- Chat messages appear immediately. Claude Code can recover history when a transcript becomes readable after startup.
- Compact dialogs and English project documentation.

### v1.4.0 — workspace search, Home icons and defaults for every workspace

- **Workspace search** in the sidebar and on Home filters by workspace or folder name, ignoring case
  and accents. Enter opens the first result, Esc clears the field.
- **Project icons on Home.** Workspace cards show the project's favicon. Without one, the app looks for
  the project icon (Tauri icons, `apple-touch-icon.png`, `icon.*`, `logo.*`) and then shows the initials.
  Lookup stays inside the project.
- **New workspace defaults are easier to find (#15)**: worker permissions and delivery are now at the top
  of Settings → App → Workspace.
- **Apply the defaults to every workspace (#15).** "Applica a tutti i workspace" copies worker permissions
  and delivery to all existing workspaces, archived ones included, after a confirmation. It applies to
  tasks started from then on and can't be undone; the other workspace settings don't change.

### v1.5.0 — workspace groups, activity, git users, dictation and Telegram

- **Workspace groups (#19)** collect related workspaces under one name in the sidebar and on Home. Assign
  them from the workspace's ⋯ menu → Gruppo. Groups can be collapsed, renamed, merged, dissolved and
  dragged; search also matches the group name. Workspaces without a group stay as they were.
- **Activity dot (#17)** on workspaces and groups, in the sidebar and on Home: pulsing green when a task or
  an agent finished in the last 5 minutes, green while working, yellow when something finished in the last
  24 hours. The "Al lavoro o finiti da poco" filter next to the search shows only those workspaces.
- **Git user of every workspace (#18)** in the sidebar, on Home and in the workspace header. You can search
  and filter by user. A name that can't be matched to a GitHub account is marked as "identità git".
- **Voice dictation in the chat (#20), Windows x64 only.** The microphone in the composer transcribes your
  voice into the draft; the message is never sent by itself. Transcription runs on the PC with whisper.cpp.
  The engine and a model are downloaded on first use, after your consent. Model, language and disk space
  are under Settings → App → General.
- **Telegram (#21, #22, #23), optional and off by default.** Link a personal bot under Settings → App →
  Telegram to receive alerts, check workspaces and queues, answer workers, decide proposals and manage
  tasks from the phone. Two more switches, each off by default, let you allow or deny agent permissions and
  chat with the sessions open on the PC: whoever controls the linked Telegram account could then command
  agents on it. Messages go through Telegram's servers and the app must be open.

### v1.6.0 — assistant, voice, all terminals, chat answers, new projects and backup

- **Assistant (#40), optional, with Claude Code.** Ctrl+Shift+A opens it on any page: ask in your own words
  what is waiting for you, or have it open a project or pause a queue. Writing to an agent, answering it,
  starting a session, resuming a queue and deciding a proposal wait for your confirmation of the exact text
  and recipient. It has no shell or file access. It starts only after your consent: questions and the context
  it reads go to the agent's service and consume your plan.
- **Talk to the assistant (#41), Windows only.** Press Parla in the panel or Ctrl+Shift+Space in the app, then
  speak and listen by turns; talk over an answer to stop it. Listening and speech stay on the PC, only the
  text reaches the assistant. Actions that write to agents or decide proposals need a spoken "conferma"; what
  the app can't read aloud in full is confirmed with the buttons. About 500 MB are downloaded on first use,
  after your consent. Headphones are recommended.
- **Terminali page (#32)** shows the running terminals of every workspace together, workers included, live and
  ready to type in, each with its project and task. Ctrl+Shift+PageDown and PageUp move between them.
- **Answer agents from the chat (#29, #30, #31).** Questions from Claude Code, the workers, Codex and OpenCode
  become cards in the chat. When an agent is stopped on something only its terminal can answer, the chat says
  so and opens that terminal below the conversation (F6 toggles it); Pi's questions are answered there.
- **Fixed: chat messages and open dialogs (#33).** A message sent from the chat could end up in a dialog the
  agent had open in its terminal and answer it. The message now stays in the composer until the dialog closes.
- **New workspace: projects not added yet (#34).** The dialog lists the project folders that aren't
  workspaces yet; choosing one fills in name and folder. The folders to search can be changed.
- **New workspace: Git repository (#35).** Optionally link the folder to an HTTPS or SSH address, to one of
  your GitHub repositories or to a new one. The same form is in the workspace settings, under Repository.
  Project files are not changed and nothing is committed or pushed.
- **Backup and transfer (#36)** under Settings → App → Backup e trasferimento saves the configuration to one
  file and restores it on another PC, after a preview of the commands and permissions it brings. The file
  doesn't contain the tokens and passwords kept by the app, but rules, launches and commands are saved as
  written: treat it as private.
- **Sidebar, Home and settings (#27, #28).** Groups show the icon of one of their projects, or initials; a
  button next to + expands or collapses all groups; Home uses the full width. In settings, projects and
  groups share one alphabetical order, with archived ones last.

### v1.7.0 — task proposals by voice, workers' questions in the chat, archived workspaces

- **Workers' questions in the chat that proposed the tasks (#51).** The chat where you planned the work shows,
  above its composer, the pending questions of the workers on those tasks, and you answer there. You can keep
  writing to that chat meanwhile, or open the worker's session from the question.
- **Decide a task proposal by voice (#52), Windows only.** The app reads action, project, number of tasks, every
  title and a short summary of each (titles only with more than six tasks), then "conferma" accepts, accepts on
  standby or discards it. It doesn't read the full specifications: they stay in the app. If a title or the
  project can't be read aloud in full, you decide with the buttons.
- **New proposals announce themselves (#53), Windows only.** While you are talking with the assistant, a task
  proposal that has just arrived is read once, as soon as nobody is speaking. "Conferma" accepts it, "annulla"
  leaves it to decide later in the app.
- **Restore an archived workspace (#54).** Ask the assistant, in writing or by voice, or use the command palette.
  The assistant first shows the workspace and what its queue will do, and waits for your confirmation. The
  workspace returns to its group without restarting the app. The assistant can't archive or remove one.

### v1.7.1 — the assistant with every agent, proposals on the board

- **The assistant works with every agent (#56).** Written or by voice, your default agent answers: Claude Code,
  OpenCode, Pi or Codex (0.179 or later). With OpenCode, Pi and Codex it uses the model you chose there, of any
  provider, local ones included; a provider added only by a plugin or extension of yours isn't available. As
  before, it has no shell or file access. The consent is per agent: if you change the default one, the app asks
  again. The one already given stays valid for Claude Code.
- **"Da accettare" on the board (#57).** A column on the left shows the task proposals that wait for you, when there
  is at least one. You accept all or some of the tasks, accept on standby or discard, without leaving the board.

### v1.7.2 — Fable among the Claude Code models

- **Fable can be selected (#59).** The chat's model menu for Claude Code now offers "Fable (ultima)", which always
  follows the latest version. It is also among the suggested models for bots, tasks and workers, for demanding work;
  Opus stays the default there.

## 6. Release checklist

- [ ] `updater.config.json`: real `owner`/`repo`
- [ ] version updated with `npm run bump -- X.Y.Z` (package.json, Cargo.toml, and lockfiles; the
      `updater: versioni sincronizzate` test fails if they diverge)
- [ ] `npm test` green locally
- [ ] `vX.Y.Z` tag created and pushed, Release appeared on GitHub
- [ ] secrets `TAURI_SIGNING_PRIVATE_KEY` / `_PASSWORD` present on GitHub
- [ ] expected assets present (setup + `.sig` + `latest.json` + exe + `.sha256`)
- [ ] `latest.json` reachable from `releases/latest/download/latest.json`
- [ ] smoke test: from a previous installation, "Check for updates" detects the new version and
      "Update and restart" installs it
