# Contributing to cli-companion

A short guide for anyone developing on the project: how to run the checks, which language to use,
where code lives, and how to add a command, a store, a contract, or an integration. The architecture
is described in [docs/DESIGN.MD](docs/DESIGN.MD) (module map, dependencies, flows) and the Tasks
Manager in [docs/BOARD.MD](docs/BOARD.MD).

## Setting up the environment

Prerequisites: Node ≥ 24 and a stable Rust toolchain (`rustfmt` and `clippy` included). The project
is Windows-first (ConPTY and WSL).

```powershell
npm ci
npm run tauri dev     # app + hot reload (frontend at http://localhost:1420)
```

With `tauri dev` running, a change under `src-tauri/` recompiles and restarts the app.

## Commands

CI (`.github/workflows/ci.yml`) runs the checks below, in the same order, on every push to `main`
and every pull request, except the frontend build and the version bump: the build runs in the
release pipeline (`build-windows.yml`, inside `tauri build`). There are two jobs, and both must pass:

- **`checks`** (Windows, `windows-latest`): every check in the table — bindings with no diff, lint,
  frontend format, types, frontend tests, Rust format, clippy, and Rust tests.
- **`checks-linux`** (Linux, `ubuntu-24.04`): lint, types, frontend tests, clippy, and Rust tests.
  It installs the same system dependencies as the `build-linux` job of `build-windows.yml`.
  Bindings, Prettier, and rustfmt are platform-independent and are not repeated. It exists because
  part of the code is under `#[cfg(windows)]`: a green Windows job says nothing about whether clippy
  and the tests also pass on Linux.

Run them locally before opening a pull request.

| What | Command | Notes |
|---|---|---|
| TypeScript bindings | `npm run bindings` | regenerates `src/bindings/` from the Rust DTOs (ts-rs; runs `cargo test export_bindings`); CI fails if `git diff src/bindings` is non-empty |
| Lint | `npm run lint` | ESLint (react-hooks, bans the gluestack/react-native stack) |
| Format (TS) | `npm run format` / `npm run format:check` | Prettier over `src`, `tests`, `scripts`, and the config files; width 120; `src/bindings` excluded |
| Types (TS) | `npm run typecheck` | `tsc --noEmit` |
| Test (TS) | `npm test` | `node --test tests/*.test.mjs` |
| Format (Rust) | `cargo fmt` / `cargo fmt --check` | from `src-tauri/`, width 120 (`rustfmt.toml`) |
| Lint (Rust) | `cargo clippy --all-targets -- -D warnings` | from `src-tauri/`: warnings are errors |
| Test (Rust) | `cargo test` | from `src-tauri/` |
| Frontend build | `npm run build` | `tsc && vite build` |
| Version | `npm run bump -- 0.18.0` | the only way to change it: updates `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, and `Cargo.lock`; see [docs/RELEASE.MD](docs/RELEASE.MD) for releasing |

### A note on `WSLENV` and `cargo test`

The backend reads the inherited `WSLENV` (Windows Terminal sets it) to append the session variables
that must cross the boundary into WSL. The logic lives in `pty::env::env_vars` and is **pure**: it
takes the inherited value as an argument, so the tests don't depend on the shell they run from and
`cargo test` passes even with `WSLENV` set. On branches created before that separation (with the old
single-file `pty.rs`), the test `session_env_is_set_and_wsl_adds_wslenv` read the real value and
failed under Windows Terminal: there, and only there, run `env -u WSLENV cargo test` (from Git Bash)
or remove the variable from your shell before investigating. If you write a new test that depends on
the environment, pass the value as an argument instead of reading it.

Another rule for network tests: **they must never talk to the real app**. The suite also runs from a
worker's terminal, where `CLI_COMPANION_SESSION`, `CLI_COMPANION_TOKEN`, and `CLI_COMPANION_PORT`
are real. For that reason `ipc` connections go through `connect_local`, which in test builds panics
if the port is the default one or the one declared in `CLI_COMPANION_PORT`: use ephemeral ports and
a fake contract.

## Language

- **Italian**: UI, documentation (`docs/`, README, this file), code comments, and commit messages.
- **English**: everything the **model** reads — the plugin skills and presets
  (`agents/presets/*.md`), the worker and reviewer prompts (`board/prompts/*.md`, `board/texts.rs`,
  `BOOTSTRAP_PROMPT`, `STOP_BLOCK_REASON`), the MCP tool instructions and descriptions, the RPC
  errors, and the notes the app writes on tasks. If you're unsure who reads a piece of text, ask
  whether it ends up in a model's context: if so, it's in English.
- A task's text (title and spec) is in the language of the conversation with Intake.
- Typed errors (`validate::ValidationError`) carry both texts (Italian for the UI, English for the
  model) on the same row of the table: a code with a single language doesn't compile.
- Identifiers, file names, and Tauri command names are in English (or in the technical vocabulary
  already in use).
- Commit messages: a one-line subject with the area (`Board UI: actions, editability, and limits read
  from the backend`), then, if needed, the why.

## Where code lives

The modules and their dependencies are in [docs/DESIGN.MD](docs/DESIGN.MD), "Module map". Rules to
keep in mind:

- **Pure logic separated from I/O.** Decisions (what to start, which event to admit, which variables
  to set, which transition is legal) live in functions without `AppHandle`, processes, or files, with
  time and randomness passed by the caller: `board/`, `automation::Registry`, `ipc/gate.rs`,
  `pty/env.rs`, `schedule.rs`, `validate/`. The effect (git, files, Tauri events, timers) is executed
  by the layer above through a trait (`Host`, `IpcHandler`, `Backend`) that tests replace with a
  fake. If a function needs a clock, pass it as a parameter.
- **The core never names an agent.** Everything specific to a coding agent lives in
  `agents/<name>/`; outside it, only the contracts are used. Enforced by `agents/architecture.rs`
  and `tests/architecture.test.mjs`. The agent for a use (worker, preset) is chosen only through
  `registry::resolve_agent`, which respects enablement, the default, and the required contract;
  readiness in an environment is reported by `agents/readiness.rs`.
- **`board` does not depend on `automation`**, and `ipc` does not import `automation`: it talks to
  the core through `IpcHandler`.
- **Input is validated at the boundary.** Branches, models, repositories, rules, names, and paths
  that end up in a command line pass through `validate/` or the module's own validator; input is
  never interpolated into a shell: what can't be represented safely is rejected (`None`/error), not
  "escaped".
- **Blocking work off the main thread.** Commands that spawn processes or touch disk or network are
  `async` and go through `crate::blocking`; synchronous commands run on the main thread and freeze
  the window.
- **Errors are never ignored.** Rust: propagate a `Result` with context or log it with `log::`.
  Frontend: `report("operation failed", err, { notify: true })` (`src/lib/errors.ts`); an error that
  is genuinely ignorable is declared with `ignoreError("reason")`.
- **Frontend.** Pure logic in `src/lib/` (no React, no Tauri), state in `src/stores/`, actions in
  `src/app/`, shared hooks in `src/hooks/` (a feature's hooks next to its components). A component
  reads what it renders with `useStore(store, selector)`; it keeps no copies of state.
- **One file, one responsibility.** When a file mixes concerns or grows long, split it into cohesive
  modules (like `board/`, `automation/`, `pty/`); long tests go in `tests.rs` or
  `<module>/tests.rs`.
- **Contract with the frontend.** A type that crosses `invoke`/`emit` is a DTO with
  `#[derive(TS)]` + `#[ts(export)]`; it is never hand-copied into TypeScript.

## Recipes

### Adding a Tauri command

1. Write the function with `#[tauri::command]` in the module that owns the domain
   (`pub async fn …(app: AppHandle, …) -> Result<T, String>`). Validate the arguments first; blocking
   work goes inside `crate::blocking(move || …)`. Decision logic goes in a separate pure function
   with its own tests.
2. If it returns or receives a new type, make it a DTO: `#[derive(TS)]` + `#[ts(export)]` next to
   `Serialize`/`Deserialize`, then `npm run bindings` and commit the generated files in the same
   commit.
3. Register it in the `tauri::generate_handler![…]` of `src-tauri/src/lib.rs`. App commands don't
   need permissions in `capabilities/default.json` (only the plugins and the window do).
4. Add the wrapper in the `api` object of `src/lib/tauri.ts`: `invoke<T>("command_name",
   { camelCaseKey })`. Tauri v2 converts arguments to camelCase (`workspace_id` → `workspaceId`).
5. If the Rust file with the command is new, add it to `tests/tauri-args.test.mjs`: the test compares
   the arguments of every registered command with the keys sent by `api` and fails if a registered
   command is never invoked by the frontend.
6. Callers invoke it from an action (`src/app/actions/`) or a hook, never directly from a component
   when it must update a store.

For an **event** to the frontend: `emit` from Rust (payload = DTO), a line in `TauriEvents`
(`src/lib/tauri.ts`), and a `useTauriEvent("name", handler)`; coding-agent and automation events are
registered in `src/hooks/useAppEvents.ts` with the handlers from `src/app/events.ts`.

### Adding a store (frontend)

1. Create `src/stores/<topic>.ts`: the state interface, the initial state, the **pure transitions**
   `(state, args) => state` (returning the same object when nothing changes, so the store doesn't
   notify), and a factory that binds them to `createStore` (`src/lib/store.ts`) with named methods,
   like `createWorkspacesStore()`; export the instance (`workspacesStore`). No React, Tauri, or CSS:
   only `import type` from the bindings and imports with the `.ts` extension, so `node --test` loads
   it without a bundler.
2. Write `tests/stores-<topic>.test.mjs` over the transitions and the store (see
   `tests/stores-workspaces.test.mjs`).
3. In components: `useStore(store, selector, isEqual?)` (`shallowEqual` for arrays and small objects).
   Shared derived selectors go in `stores/selectors.ts`; writes go through `src/app/` functions that
   read with `getState()`.

### Adding an on-disk file migration

Structured files go through `store/`: a static `JsonFile` with a migration chain. A file's version is
the number of its steps: to change the format **append a step at the end** (a pure function
`Value -> Value`, with its own test) and never modify one that's already released. A file without an
envelope is version 0. For a new value with a default, `#[serde(default)]` is enough; a step is needed
when you rename, move, or convert. How recovery behaves (dated backups, warnings, unreadable files)
is in DESIGN.MD, "`store/`".

### Adding an on-disk file

Declare every new file or folder of the app data folder in `DATA_ENTRIES` (`transfer/data_files.rs`), as included in
the configuration export or excluded from it: a test fails until you do. An included file also needs a field in
`Config` and a line in `config_files!` (`transfer/bundle.rs`), its rule in `transfer/merge.rs`, its write in
`transfer/apply.rs`, and, on reading, the same checks the interface applies. See DESIGN.MD, "`transfer/`".

### Adding an RPC method / MCP tool

Add the method to `Method` in `automation/roles.rs` (wire name, `ALL`, `roles`: the `match` is
exhaustive and forces you to decide which roles — `worker`, `reviewer`, `planner`, `session` — may
call it), the handler in `automation/rpc.rs` (or in the owning module), and the tool definition, with
an English description, in `mcp/tools.rs`. A test verifies that the role table and the exposed tools
match. Update BOARD.MD, "MCP tools".

### Adding a coding-agent contract

Don't add `if agent == "…"` in the core. Add a file in `src-tauri/src/agents/contracts/` with the
trait (and the types it exchanges), a field in `Capabilities` (and in `declared()` and `Capability`),
the test in `agents/conformance.rs`, the implementation in the existing integrations (even `None`),
and in the `FakeIntegration` used by tests. Then update the wiki guide. Details:
[docs/wiki/integrare-un-coding-agent.md](docs/wiki/integrare-un-coding-agent.md), "When a contract
isn't enough".

### Adding a coding-agent integration

A folder `src-tauri/src/agents/<name>/` with a struct implementing `AgentIntegration` and the
contracts the agent supports (all declared in `capabilities()`, present or `None`), a line in
`INTEGRATIONS` in `agents/registry.rs`, and one in the two architectural tests
(`agents/architecture.rs`, `tests/architecture.test.mjs`). The UI and the Tauri commands are generic
and untouched; `cargo test conformance` verifies every registered integration on its own. An
integration appears to users only once they enable it (Settings → General → Integrations), and each
capability (presets, workers, models) only if it declares the relevant contract. The full procedure,
checklist, and a worked example (OpenCode) are in the guide:
[docs/wiki/integrare-un-coding-agent.md](docs/wiki/integrare-un-coding-agent.md).

### Adding a preset

An entry in `PRESETS` (`agents/presets.rs`) and a file `agents/presets/<id>.md` (a complete SKILL.md,
in English). Every integration that declares `presets` ships it in its package, and the app exposes
the quick launches `builtin:preset:<id>` (with the workspace agent) and `builtin:preset:<id>@<agent>`
(the "Launch with…" submenu). The text names no agent and no model: it reads them from
`get_workspace_settings` (verified by a test in `agents/presets.rs`).

## Tests

- **TypeScript**: `tests/*.test.mjs` with `node:test`. Pure modules from `src/lib/` and `src/stores/`
  are tested directly (Node type-stripping, no bundler). There are also "contract" tests that read
  the sources: `tests/tauri-args.test.mjs`, `tests/bindings.test.mjs`, `tests/architecture.test.mjs`.
- **Rust**: unit tests in a `#[cfg(test)]` module at the bottom of the file or, when long, in
  `tests.rs` / `<module>/tests.rs`. `automation` is tested with a fake `Host` (inline timers), `mcp`
  with a fake `Backend`, `ipc` with ephemeral ports. Every behaviour change brings its tests: happy
  path, edge cases, and failures.
- Before opening a PR: `npm run bindings` (no diff), `npm run lint`, `npm run format:check`,
  `npm run typecheck`, `npm test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`.

## Documentation

If you change a flow, a contract, or the module structure, update [docs/DESIGN.MD](docs/DESIGN.MD);
if you change the queue's model, lifecycle, delivery, or MCP tools, [docs/BOARD.MD](docs/BOARD.MD).
Paths and names cited in the documents must exist in the code: check them before writing them.
