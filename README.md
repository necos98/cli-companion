# cli-companion

**A desktop workspace companion for coding agents.** Manage local and WSL2 workspaces, open them in
tabbed, grid-arranged integrated terminals, and run coding agents on a deterministic task queue —
from an idea to a reviewed, delivered pull request.

- **Frontend** — TypeScript, React 18, Vite, Tailwind CSS v4, xterm.js
- **Backend** — Rust on [Tauri v2](https://v2.tauri.app/)
- **Platforms** — Windows (primary, via ConPTY), WSL2 targets, and Linux builds

---

## Screenshots

> [!NOTE]
> Screenshots are on the way. Until they land, the sections below describe the app in words.

<!--
  TODO(screenshots): add PNGs under docs/assets/screenshots/ and reference them here, e.g.

  <p align="center">
    <img src="docs/assets/screenshots/terminals.png" width="480" alt="Terminal grid grouped by workspace" />
    <img src="docs/assets/screenshots/tasks-manager.png" width="480" alt="Tasks Manager Kanban board" />
  </p>
-->

## What it does

cli-companion turns a coding agent (Claude Code, OpenCode, Pi, or Codex CLI) into a managed,
long-running team around your repositories:

- **Workspaces** — local folders or WSL2 distros, each with its own terminals, worker rules,
  delivery mode, repositories, and task queue.
- **Terminals** — every workspace gets a tab; its terminals live in a resizable grid (drag to reorder,
  maximize with the button, a double-click, or <kbd>Ctrl+Shift+M</kbd>). On exit the app saves tabs,
  groups, layout, and scrollback, and restores them on the next launch (including Claude Code
  session resume). Drag a divider or focus it and use the arrow keys to resize. Column widths are independent per row. Double-click a divider or press Home to reset the grid. Proportions are saved per workspace and pane count.
  The **Terminali** page shows the running terminals of every workspace together, live and ready to type in, each
  with its project and task (<kbd>Ctrl+Shift+PageDown</kbd> / <kbd>PageUp</kbd> to move between them).
- **Chat** — write your first prompt, attach files and choose the role, model and reasoning level before
  launching an agent. Click the context ring for token usage and available capacity where supported.
  Review proposals in the originating chat, accept or discard them, and track accepted tasks. Open the details to select a subset or accept on standby.
  Manual Codex sessions start with full access, without sandboxing or command approvals. Automated
  workers use the workspace permission policy.
- **Assistant** (optional, with Claude Code, OpenCode, Pi or Codex) — press <kbd>Ctrl+Shift+A</kbd> on any page and ask in your own words:
  what is waiting for you, how the last task went, open a project, pause a queue. Writing to an agent, answering it,
  starting a session, resuming a queue, deciding a proposal or restoring an archived workspace only happens after you
  confirm the exact text and recipient. It can tell you which workspaces are archived and bring one back, not archive
  or remove one. The default agent answers, with its own sign-in; with OpenCode, Pi and Codex, also the model you chose
  there. It has no shell or file access. Questions and what it reads to answer go to the agent's service and
  consume your plan, so it starts only with your consent, asked again for another agent; the conversation stays in memory.
- **Talk to the assistant** (Windows) — press **Parla** in the assistant's panel, or <kbd>Ctrl+Shift+Space</kbd> anywhere in
  the app, then speak and listen by turns without touching anything. Talk over an answer to stop it. Before writing to
  an agent the app reads the request aloud and runs it only if you say "conferma"; "annulla" drops it. If it can't
  read all of it aloud (a long text, code, links), you confirm it with the buttons in the panel. A task proposal is
  the exception: to accept it, accept it on standby or discard it by voice, you hear the project, the number of tasks, every
  title and a short summary of each (titles only with more than six tasks), not the full specifications. If a task proposal
  arrives while you are talking, the app tells you by itself as soon as nobody is speaking, reads it once and waits:
  "conferma" accepts it, "annulla" leaves it to decide later in the app. Your voice
  stays on your PC: only the text reaches the assistant. The title bar shows when the microphone is on and turns it off with a
  click; after two minutes of silence it turns itself off. The first use asks before downloading the components (about 500 MB).
  Choose voice, speed, pause length, hold-to-talk and a shortcut that also works in the background under
  Settings → App → General. Headphones work best.
- **Voice dictation** (Windows) — press the microphone in the chat composer and speak: the text lands in
  your draft for you to review and send. Transcription runs on your PC with
  [whisper.cpp](https://github.com/ggml-org/whisper.cpp), so audio never leaves it. The first use asks
  before downloading the engine and a model (about 145 MB, or 470 MB for the more accurate one); after
  that it works offline. Choose model and language, or free the space, under Settings → App → General.
- **Workspace preferences** — choose worker permissions and delivery defaults for new workspaces.
  The sidebar and workspace header show project icons found locally.
- **Notifications** — choose a file or record up to eight seconds for each notification sound under
  Settings → App → General → Sounds. Configure completion alerts for accepted task groups, goals and milestones separately. These alerts leave roadmap states unchanged.
- **Telegram** (optional) — link your own bot to get an alert when a task finishes or fails, when a worker
  asks a question or waits for a permission, and when there is a new proposal. Ask for the state of your
  workspaces and queues with `/stato`, `/workspace` and `/coda`, and act from the phone: answer a worker,
  decide proposals (`/attesa`), retry or stop a task, pause a queue. Allowing or denying an agent's
  permissions from Telegram is a separate switch, off by default: whoever controls that Telegram account
  could authorize commands on your PC. Another switch, also off by default, lets you carry on the chat with
  a session already open on the PC: choose it with `/sessioni`, write, and get the agent's final reply
  (`/ferma` interrupts it, `/esci` leaves). Your messages command that agent, and its replies go through
  Telegram's servers. The guided setup is under
  Settings → App → Telegram: the bot answers only your account and its token stays in the system keychain.
  It works while the app is open and the PC is on; messages go through Telegram's servers.
- **Tasks Manager** — choose per-project queues or a single global queue, with a deterministic scheduler and
  self-delivering workers, with a proposal flow, dependency graph, review and planning task kinds,
  optional E2E gating, and delivery via commit, push, local merge, or PR.
  Put tasks on standby when queuing, accepting or retrying them. Release sends them to the end of
  the queue. Tasks waiting for a disabled agent stay queued until an agent is available.
  Under Settings → App → Hours, global mode allows 1–16 concurrent tasks across workspaces (default 1).
  Reorder tasks on Home by dragging, moving to the top or pressing Alt+↑/↓. A blocked project does
  not hold up other projects.
- **Project layer** (optional) — a roadmap of milestones and goals, a backlog, and recorded
  decisions on top of the queue, for a long-term view without tracking files in the repo.
- **Coding-agent integrations** — a plugin/extension per agent for end-of-turn notifications, an
  MCP server, preset skills, and (where supported) a unified chat view.
- **Headroom proxy** (optional) — routes Claude Code and Pi on Windows through a local
  context-compression proxy so long sessions fit in the context window.
- **Backup and transfer** — save the whole configuration to one file and find it again on another PC
  (see [Moving to a new PC](#moving-to-a-new-pc)).
- **Signed auto-updates** — the installer checks a signed manifest and updates itself.

See [docs/DESIGN.MD](docs/DESIGN.MD) for the architecture and
[docs/BOARD.MD](docs/BOARD.MD) for the Tasks Manager contract.

## Supported coding agents

| Agent | Version | Worker automation | Notifications | Unified chat | Usage limits |
|---|---|:-:|:-:|:-:|:-:|
| [Claude Code](https://code.claude.com/docs/en/overview) | current | ✅ | ✅ | ✅ | ✅ |
| [OpenCode](https://opencode.ai/) | 2.x | ✅ | ✅ | ✅ | — |
| [Pi](https://www.npmjs.com/package/@earendil-works/pi-coding-agent) | 1.x | ✅ | ✅ | ✅ | — |
| [Codex CLI](https://github.com/openai/codex) | 0.x | ✅ | ✅ | ✅ | ✅ |

Each agent is an *integration* behind a common contract — the core never hard-codes an agent.
Enable, install, and choose the default in **Settings → General → Integrations**. Add a new agent by
following [docs/wiki/integrare-un-coding-agent.md](docs/wiki/integrare-un-coding-agent.md).

## Installation

Windows builds ship as a signed NSIS installer attached to each GitHub release; the in-app updater
downloads and verifies it automatically.

- **Windows** — download `cli-companion_<version>_x64-setup.exe` from the
  [latest release](https://github.com/necos98/cli-companion/releases/latest) and run it.
- **Linux** — `.deb` and a `.tar.gz` of the x86-64 binary are published per release (manual
  updates; requires GTK 3 and WebKitGTK 4.1).

## Moving to a new PC

1. On the old PC, open **Settings → App → Backup e trasferimento** and choose **Esporta…**. Check the list of what
   the file contains and the possible secrets it points out, then save it.
2. On the new PC, install cli-companion, Git, [GitHub CLI](https://cli.github.com/), and your coding agents, and run
   `gh auth login`.
3. Copy the file over, open the same page, and choose **Importa…**. If your projects live elsewhere, change their root
   folder (for example `C:\Projects` to `D:\Lavoro`), and choose which Git projects to clone.
4. Read the commands and permissions the file brings, then confirm. Nothing is run, and the previous configuration is
   kept in a backup.
5. Follow the closing summary. Projects without Git must be copied by hand: until you point at their folder they stay
   under **Workspace da completare**.

The file never contains the tokens and passwords kept by the app, the Telegram link, the dictation and voice components,
terminal history, or task queues. Rules, launches, and commands are saved as you wrote them: treat the file as private.

## Development

Prerequisites: Node ≥ 24 and a stable Rust toolchain.

```powershell
npm ci
npm run tauri dev      # app + hot reload (frontend at http://localhost:1420)
```

Common commands:

```powershell
npm test               # node --test tests/*.test.mjs
npm run lint           # ESLint (react-hooks, bans the gluestack/react-native stack)
npm run format         # Prettier on src/ and tests/ (format:check to verify only)
npm run typecheck      # tsc --noEmit
npm run bindings       # regenerate src/bindings/ from the Rust DTOs (ts-rs; runs cargo test)
npm run build          # tsc && vite build (frontend only, into dist/)
npx tauri build        # full build + Windows bundle (NSIS, signed; needs TAURI_SIGNING_* secrets)
cargo check            # from src-tauri/: backend only
cargo fmt              # from src-tauri/: rustfmt (cargo fmt --check to verify only)
cargo clippy --all-targets -- -D warnings   # from src-tauri/
cargo test             # from src-tauri/
```

CI (`.github/workflows/ci.yml`) runs these checks on every push to `main` and every pull request on
Windows and Linux. Run them locally before opening a PR — see
[CONTRIBUTING.md](CONTRIBUTING.md).

## Versioning

The version lives in `package.json` and `src-tauri/Cargo.toml` (`tauri.conf.json` inherits it from
Cargo.toml). A single command updates it, lockfiles included:

```powershell
npm run bump -- 0.18.0
```

The current version is that of the latest `v*` git tag.

## Documentation

| Document | Contents |
|---|---|
| [CONTRIBUTING.md](CONTRIBUTING.md) | Project language, where code lives, how to add a Tauri command, a store, a contract, or an agent integration |
| [docs/DESIGN.MD](docs/DESIGN.MD) | Architecture, module map, main flows, design decisions |
| [docs/BOARD.MD](docs/BOARD.MD) | Tasks Manager: queue, delivery, scheduler, MCP tools, review, planning, E2E |
| [docs/PROJECT.MD](docs/PROJECT.MD) | The optional Project layer (roadmap, milestones, goals, backlog, decisions) |
| [docs/RELEASE.MD](docs/RELEASE.MD) | Creating the GitHub repo, Windows/Linux CI, publishing a release |
| [docs/UPDATER.MD](docs/UPDATER.MD) | How the signed updater, `latest.json`, and signing keys work |
| [docs/wiki/integrare-un-coding-agent.md](docs/wiki/integrare-un-coding-agent.md) | How to add a new coding agent (contracts, procedure, OpenCode as the reference integration) |

## Contributing

Contributions are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull
request; it covers the project language, the code layout, and the full pre-PR checklist.

## License

No license file is present in this repository yet.
