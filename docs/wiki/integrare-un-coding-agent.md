# Integrating a new coding agent

> **cli-companion doesn't know how a coding agent works. It offers contracts; the integration
> implements the ones it needs, and it's the implemented contract that makes the agent work.**

This guide explains how to add an agent (Claude Code is the first reference integration, OpenCode the
second, Pi the third, and Codex the fourth, described at the end with what was tested). One rule
applies:
**the core never names a specific agent**. Everything specific to an agent (commands, flags, hook
format, configuration folders, permission syntax) lives in `src-tauri/src/agents/<id>/`. An
architectural test (`src-tauri/src/agents/architecture.rs` and `tests/architecture.test.mjs`) fails if
a reference to an agent appears outside that folder.

Index: [The model](#the-model) · [The contracts](#the-contracts) ·
[Procedure](#step-by-step-procedure) · [Final checklist](#final-checklist) ·
[Reference integration n. 2: OpenCode](#reference-integration-n-2-opencode) ·
[Reference integration n. 3: Pi](#reference-integration-n-3-pi) ·
[Reference integration n. 4: Codex](#reference-integration-n-4-codex)

## The model

An integration is a struct implementing the `AgentIntegration` trait
(`agents/contracts/integration.rs`).

**Mandatory core** (without it the agent doesn't exist):

| Method | Purpose |
| --- | --- |
| `id()` | Stable id, `[a-z0-9-]` without leading/trailing hyphens. Appears in `--notify`, in the package folders, in the API, and in the `agent` field of tasks. It doesn't change anymore. |
| `display_name()` | Name shown in the interface. |
| `detect(&Target)` | Detects the agent in a target (Windows or a WSL distro) and returns `Detection { found, version, path }`. It can launch processes: the core calls it off the main thread, with a timeout (`detection::DETECT_TIMEOUT`). |
| `interactive_command()` | Line typed into the tab's shell to start the agent. It must work in PowerShell, cmd, and bash (no `$`, backtick, `%`, `!`). It's also the basis of the built-in launch `builtin:<id>`. |

**Capabilities** (everything else): `capabilities()` returns a `Capabilities` struct with one
`Option<&dyn Trait>` field per contract (`agents/contracts/capabilities.rs`). `Capabilities` has
**no `Default`**: every integration lists all the fields, `Some(self)` or `None`. When a contract is
added to the core, every integration stops compiling until it decides, and that's intended: there are
no "unsupported" default implementations that hide a gap. The conformance test checks that `declared()`
matches the present fields.

Rule for whoever integrates: **declare only what you can really do**. A `None` contract is a
legitimate choice and the core handles it (see each contract's table); a declared but poorly done
contract is a defect.

| Contract | Field | Trait | Contract file |
| --- | --- | --- | --- |
| Package | `package` | `IntegrationPackage` | `contracts/package.rs` |
| Hook events | `hook_events` | `HookEvents` | `contracts/hook_events.rs` |
| Session resume | `session_resume` | `SessionResume` | `contracts/session_resume.rs` |
| Worker automation | `automation` | `WorkerAutomation` | `contracts/automation.rs` |
| Worker permissions | `worker_permissions` | `WorkerPermissions` | `contracts/worker_permissions.rs` |
| Plugin skills | `plugin_skills` | `PluginSkills` | `contracts/plugin_skills.rs` |
| User skills | `user_skills` | `UserSkills` | `contracts/user_skills.rs` |
| Usage limits | `usage_limits` | `UsageLimits` | `contracts/usage_limits.rs` |
| Session usage | `session_usage` | `SessionUsageReader` | `contracts/session_usage.rs` |
| Input profile | `input_profile` | `InputProfileSource` | `contracts/input_profile.rs` |
| Models | `models` | `ModelCatalog` | `contracts/models.rs` |
| Effort | `effort` | `EffortLevels` | `contracts/effort.rs` |
| Bot interactive launch | `interactive_launch` | `InteractiveLauncher` | `contracts/interactive_launch.rs` |
| Proxy routing | `proxy_routing` | `ProxyRouting` | `contracts/proxy_routing.rs` |
| Exploration delegation | `exploration_delegation` | `ExplorationDelegation` | `contracts/exploration_delegation.rs` |
| Chat | `chat_bridge` | `ChatBridge` | `contracts/chat_bridge.rs` |
| Startup dialogs | `startup_dialogs` | `StartupDialogs` | `contracts/startup_dialogs.rs` |
| Assistant | `assistant` | `AssistantRuntime` | `contracts/assistant.rs` |

The frontend doesn't know the contracts by agent name: it receives the declarative data
(`agent_profiles`: declared contracts, input rules, resume data, limits notice, permission texts) and
acts on those.

### Registered, enabled, chosen, ready

Adding the integration to the registry (`INTEGRATIONS`) only says it **exists**. What the user sees
and uses depends on four steps, all in the core: none is integration code.

1. **Enabled.** The user enables integrations from Settings → General → Integrations
   (`integrations.json`, see `agents/enablement.rs`). A newly registered integration does **not**
   enable itself for whoever already has the file; at first launch (missing file) the ones with a
   package already installed are enabled, and if there are none, the first of the registry. The default
   is always among the enabled. A disabled one doesn't appear in launches, task forms, worker choices,
   or `get_workspace_settings.agents`.
2. **Chosen.** `registry::resolve_agent(explicit, workspace_agent, use)` chooses the agent of each use:
   first the explicit choice (a task's or a Bot's agent), then `Workspace.agent`, then the global
   default. The use decides the contract the integration must declare (`AgentUse::required`: today
   only `Worker` → `automation`). An unknown, disabled, or contract-less choice is an error
   (`AgentUnavailable`: `unknown agent: <id>`, `<name> is disabled: enable it in the integrations
   settings`, `<name> does not support automated sessions`), **never a fallback** to another agent.
   Never write an `if agent == ...` in the core to choose: go through the resolver.
3. **Ready.** To know whether something can start in an environment the core uses `Readiness`
   (`agents/readiness.rs`), in order: disabled, agent not found (`detect`), package not installed
   (`package.is_installed`), package of another version (`package.version` different from the installed
   one), ready. Without the `package` contract only detection counts. The probe launches processes:
   it's a 30 s cache and is cleared at every install or removal. Consequences for whoever integrates:
   `detect` must be reliable and time-limited, and `version` must be stable and must change **only**
   when what you generate changes; an unstable `version` leaves the integration forever "To update" and
   its tasks waiting.
4. **Declared contracts.** What appears depends on `capabilities()`:

| What the user sees | Contract needed | Without the contract |
| --- | --- | --- |
| Card in Integrations, launch `builtin:<id>` ("+ Terminal") | only the core | — |
| Install / Update / Remove, "Ready" state | `package` | no action; ready as soon as detected |
| End-of-work notifications, tab resume | `hook_events`, `session_resume` (with `package` for the hooks) | no notifications / resume |
| Plugin skills in Bots (a Bot with a plugin skill) | `plugin_skills` (requires `package`) | the Bot can't use that agent: `does not ship the plugin skills` |
| Worker and task agent, the forms' **Agent** field | `automation` | not selectable; as workspace or task agent: `does not support automated sessions` |
| `agents` list of `get_workspace_settings` (models, `rule_format`, readiness) for Intake and Project Setup | none: all the enabled ones are there | — |
| Worker allow/deny rules for the agent | `worker_permissions` | the rules are refused; `rule_format` is `null` |
| Model suggestions (task forms, worker settings, MCP tools), name validation | `models` | no suggestion; the name counts only as a safe shape |
| "Bot" entries of the launch menu (`bot:<id>`) and its launch | `interactive_launch` | the entry is there but blocked: `<name> does not support launching Bots.` |
| Agent sessions routed through the Headroom proxy (Windows) | `proxy_routing` | the agent always starts direct, without warnings |
| Exploration delegation paragraph in `get_task` (review, research, bug fix, refactoring, generic work) | `exploration_delegation` | no paragraph: the worker explores on its own |
| Usage limits, per-session tokens, own keys | `usage_limits`, `session_usage`, `input_profile` | absent |

The order of the entries in the registry is the order in which the integrations are shown and the one
from which one starts the first time; it no longer decides the default agent, which the user chooses.

### The two channels between agent and app

Two mechanisms of the app, independent of the agent, are what the integration must connect to the
agent:

- **Hook channel** (`src-tauri/src/ipc/`). The agent runs `<exe> --notify <event> <agent_id>` every
  time something happens. Allowed events: `session-start`, `finished`, `session-end`, `needs-input`,
  `permission-request`, `question` (`HookEventKind`); separate is `chat`, which carries the chat frames (chapter
  16) and doesn't go through `HookEvents`. The exe reads the variables `CLI_COMPANION_SESSION`
  (owning tab; without it, the event is ignored with exit 0), `CLI_COMPANION_TOKEN` (that session's
  secret, not a global app token), and `CLI_COMPANION_PORT`, which the app sets in the terminal (on
  WSL also in `WSLENV`). The hook's stdin, if present, goes through `HookEvents::normalize`. The only
  allowed output on stdout is the end-of-turn block decision. Details in `docs/DESIGN.MD`, `ipc/`.
- **MCP server** (`src-tauri/src/mcp/`). The agent starts `<exe> --mcp` as a stdio MCP server named
  `cli-companion`. It inherits the same terminal environment variables: outside cli-companion it
  exposes zero tools. The tools (`get_task`, `complete_task`, `propose_tasks`, ...) depend on the
  session's role (worker, reviewer, normal session): see `docs/BOARD.MD`.

An agent that can't run a command at an event, or can't load an MCP server, can't usefully declare
`package`: most of the contracts below depend on the package.

## The contracts

For each: purpose, signature, what the core does when it's there and when it's missing, which
conformance tests (`agents/conformance.rs`) concern it. The tests run on every registered integration
and on a `FakeIntegration` (`agents/testing.rs`), and the suite itself is tested against deliberately
broken integrations (`Flaw`).

### 1. Package: `IntegrationPackage`

**Purpose.** The files the app generates and installs *inside* the agent so the agent talks to the
app: the hooks that call `--notify`, the declaration of the MCP server `cli-companion` (`<exe> --mcp`),
and the preset skills.

**Signature** (`contracts/package.rs`).

```rust
fn version(&self, ctx: &InstallCtx, target: &Target) -> Option<String>;
fn files(&self, ctx: &InstallCtx, target: &Target) -> Result<Vec<PackageFile>, String>;
fn is_installed(&self, target: &Target, det: &Detection) -> bool;
fn install(&self, ctx: &InstallCtx, target: &Target, det: &Detection) -> Result<String, String>;
fn uninstall(&self, ctx: &InstallCtx, target: &Target, det: &Detection) -> Result<String, String>;
```

- `InstallCtx { exe, data_dir }` carries the current exe (the hooks' command) and the data folder;
  `exe_for(target)` translates it for WSL (`/mnt/c/...`), `plugin_root(agent_id, target)` gives the
  generated package folder: `<app data>/agent-plugins/<id>/<target>/`.
- `version` and `files` are **pure**: no process, no disk. `version` must change when the hooks, the
  MCP declaration, or the skills change (for Claude Code it's `<release>-h<hash>`): the core compares
  it with the installed one to report the packages to update. `None` = not computable, never to
  update. The hash is computed with `fnv32` (`contracts/package.rs`, exported by `agents`), the same
  function for all integrations: don't write another one.
- `files` returns relative paths, with straight slashes, no `..`, no duplicates, no BOM.
- `install`/`uninstall` return the log of the steps. The core serialises them per (agent, target) pair
  with `with_target_lock`.

**Core with the contract.** Install/remove/update interface (the `install_agent_plugin`,
`remove_agent_plugin`, `agent_plugins_update` commands), "installed" state per environment, "to
update" warning.

**Core without the contract.** The agent appears in the list, but `installed` is always `false` and
installation answers "it has no package to install". Without a package no hooks or MCP arrive: no
end-of-work notifications, no workers, no presets.

**Conformance** (`package`): `version` non-empty, without spaces, and stable across two targets;
`files` succeeds for Windows and WSL; relative paths, with straight slashes, no `..`, no duplicates,
no BOM.

### 2. Hook events: `HookEvents`

**Purpose.** Normalise the raw stdin the agent passes to the hook into a neutral `HookEvent`, and say
how to make a turn the app blocked continue.

**Signature** (`contracts/hook_events.rs`).

```rust
fn normalize(&self, kind: HookEventKind, raw: &str) -> HookEvent;
fn stop_block_output(&self, reason: &str) -> String;
```

- `HookEvent` has only optional fields: `agent_session_id`, `wait`, `message`, `already_continuing`,
  `background_work`, `start_source`, `end_reason`, `transcript_path`, `tool_name`, `tool_summary`,
  `call` (below), `tool_summary_complete` (true only if the summary is the whole request: nothing cut, no other
  parameter left out; when in doubt, false: from Telegram such a request can only be denied). You
  fill what the agent provides. The agent's field names (`session_id`, ...) stay in the integration's
  file.
- `wait` says what the agent waits for in a `needs-input`, with a neutral `WaitKind` type:
  `Permission` (a permission dialog), `Idle` (turn ended, the session has been waiting for a message
  for a while: it isn't stuck on a dialog), `Question` (a question to the user), `Other` (unclassified
  wait). It's the integration that translates its own notification types: Claude Code maps
  `permission_prompt`, `idle_prompt`, and `elicitation_dialog`, and an unknown type to `Other`. The
  core never sees the raw value: a worker waiting `Idle` stays `running`, every other wait takes it to
  `needs_input`, and a `needs-input` of wait `Permission` that shortly follows a `permission-request`
  of the same tab is a duplicate and is dropped. On the wire `notification_type` carries the neutral
  type's name (`permission`, `idle`, `question`, `other`), chosen by the protocol.
- `normalize` is tolerant: empty or malformed input gives an event without details, never an error.
- `stop_block_output` is the line written to stdout by the end-of-turn hook when the app answers
  `{"block": "<reason>"}` (a worker that ends its turn without having called `complete_task`): it must
  make the agent continue. It's the only output `--notify` produces. The format is decided by the
  integration: for Claude Code the agent itself reads it, for OpenCode one of our plugins (see the
  last section).
- `permission_output` (optional, default `None`) is the line written to stdout by the permission
  request hook when the user decides from the chat card or from Telegram: it receives a neutral `PermissionVerdict`
  (`Allow` or `Deny { message }`) and translates it into the agent's format. `None` = the hook can't
  receive a decision and the agent asks in its terminal. Claude Code writes
  `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":..}}}` (never
  `updatedPermissions`: no "always allow").
- `question` (a field of the normalised event, `question` event only) is the neutral `QuestionRequest` the chat
  shows (`chat/question.rs`). Leave it `None` for a request you can't represent in full: it stays in the
  terminal.
- `call_mark(raw)` (optional, default `None`) says which tool call a `chat` hook starts (`Started`) or ends
  (`Ended`); the field `call` of the normalised event says which one asks (`Asks`), for `permission-request` and
  `question`. A `ToolCallMark` has the call's `id` if the hook has it, a `print` (a fingerprint equal in every hook of
  the same call, never the content) and `detached` (a sub-agent's call, which can outlive the turn). The core uses
  them to know when a dialog is really over. Needed only with `types_in_terminal: true`: without them a dialog is
  considered open until the turn ends.
- `question_output(raw, reply)` (optional, default `None`) is the line written to stdout by that hook when the
  user answers in the chat. `raw` is the stdin of the same hook: bind the output to that request, never approve
  another tool, and never override the user's permission rules. `None` = the agent asks in its terminal.

**Core with the contract.** `--notify` reads stdin (1 MB cap) and passes it to `normalize`; the app
uses the details for the agent session id (resume), the transcript (usage), the text of the requested
permissions, and to distinguish a real end of turn from a blocked one or one with background work.

**Core without the contract.** The event leaves anyway, without details, and there's never block
output: notifications work, but no session id (resume has nothing to resume), no usage, and a worker
that ends its turn without delivering isn't made to continue.

**Conformance** (`hook_events`): for every `HookEventKind` the inputs `""`, `"not json"`, `"[]"`,
`"{}"` give `HookEvent::default()`; `stop_block_output("x")` isn't empty and contains the reason.

### 3. Session resume: `SessionResume`

**Purpose.** Tell the frontend how to resume a tab's conversation after the app restarts. It's only
data: the frontend knows nothing about how an agent resumes a session.

**Signature** (`contracts/session_resume.rs`).

```rust
fn resume_spec(&self) -> ResumeSpec;
// ResumeSpec { command_names, strip_flags: Vec<ResumeFlag>, resume_template }
```

- `command_names`: program names (lowercase, no spaces); the first is the canonical one, used when the
  tab isn't running the agent. The frontend needs them to recognise which agent a tab belongs to from
  the launch command.
- `strip_flags`: resume/continue flags to remove from the original command (`names` with the hyphen,
  `takes_value`).
- `resume_template`: template with the placeholders `{command}` and `{id}`, each **once**.

The id that replaces `{id}` is the one reported by the `session-start` hook
(`HookEvent::agent_session_id`): without `hook_events` there's none.

**Core with the contract.** The frontend saves the agent session id and on reopening relaunches the
resume command.

**Core without the contract.** The tab reopens with the original command (or an empty shell): no
resume.

**Conformance** (`session_resume`): `command_names` non-empty and lowercase; the interactive
command's program is among the `command_names`; flag names starting with `-`; each placeholder exactly
once; the resulting command is shell-safe.

### 4. Worker automation: `WorkerAutomation`

**Purpose.** Build the command that starts an automatic session (a Tasks Manager worker) without a
user.

**Signature** (`contracts/automation.rs`).

```rust
fn command(&self, env_kind: TargetKind, req: &AutomationRequest) -> Option<AutomationLaunch>;
// AutomationRequest { bootstrap_prompt, permission_mode, model, permissions_file, effort }
// AutomationLaunch  { command: String, env: Vec<(String, String)> }
```

- `bootstrap_prompt`: safe ASCII, guaranteed by the caller; asks the agent to call `get_task`.
- `permission_mode`: `Plan` | `Default` | `AcceptEdits` | `Bypass` (`PermissionMode::ALL`, from the
  most restrictive). The integration maps each level onto what the agent offers.
- `model`: already validated (generic shape `validate::valid_model_shape` and the agent's
  `ModelCatalog::is_valid`), but the integration **revalidates**.
- `effort`: `Option<Effort>`, see contract 12. The integration receives it only if it declares it and
  accepts it; with `None` the command is identical.
- `permissions_file`: rules file prepared by the `WorkerPermissions` contract *of the same
  integration*, already in the target's path format.
- The result is an `AutomationLaunch` with two parts. `command` is typed into the tab's shell: valid
  in PowerShell, cmd, and bash. `None` = request not safely representable. Everything that can't be
  put literally between double quotes is refused (`is_shell_safe_path` for paths).
- `env` are the environment variables that the **core** sets on the tab's process *before* the shell
  starts (the backend prepares them for that tab, `pty/staged_env.rs`, and `pty_spawn` consumes them
  once; the frontend can't set them). For an agent configured through the environment (model,
  permission rules, configuration file) it's the right channel: **no shell syntax**, so it works the
  same in PowerShell, cmd, and bash, and the values are literal (JSON included, without escaping). On
  WSL they cross the boundary with `WSLENV`, with the `/u` flag (from Windows to WSL, value unchanged):
  the value must therefore be **already in the target's path format** (a rules file path on WSL is
  `/mnt/c/...`, as for `permissions_file`). The variables reach all the tab's processes, not only the
  agent.
- Validators (`contracts/automation.rs`): the **name** is `[A-Z_][A-Z0-9_]{0,63}` and can't be reserved
  (`CLI_COMPANION_*`, `WSLENV`, `PATH`, `TERM`, `COLORTERM`); the **value** is at most 32 KiB and
  without control characters (NUL, newline, tab); no repeated name. The registry
  (`automation_command`) refuses an integration that produces invalid ones with the English error
  `<name> returned an invalid environment variable for automated sessions: <NAME>`, without falling
  back on anything else. `first_invalid_env_name` applies the three rules together.
- The command must start the agent **with the MCP server `cli-companion` usable without prompts** (for
  Claude Code a permission rule on the server): a worker that can't call `get_task` does nothing.

**Core with the contract.** `automation_command(agent_id, env_kind, req)` is used by the scheduler to
start workers with the **task's** agent, and the agent appears as a choice for the workspace (Settings
→ Worker) and for a task (the forms' **Agent** field, the MCP tools `propose_tasks`/`update_task`). A
task whose agent isn't `Ready` in the workspace environment stays queued until it is (see "Registered,
enabled, chosen, ready").

**Core without the contract.** `"<name> does not support automated sessions"`: it can't be chosen as
a task or workspace agent, and tasks don't start with that agent. `registry::default_agent()` (the
default: the first of the registry until the user chooses) **must** declare `automation`: conformance
verifies it. If the user chooses as default an agent without `automation`, creating a task without an
explicit agent (and without a workspace agent) fails with that error instead of falling back on
another agent.

**Conformance** (`automation`): for every target and every `PermissionMode` there's a launch whose
`command` contains the prompt and is shell-safe, and whose `env` has valid names and values and no
duplicate name (the message says target and mode); prompts with `" $ \` % ! \\` or a newline, or
empty, refused; a valid model (the first recommended from the catalogue) accepted, invalid models
(empty, spaces, `;`, `"`, 65 characters) refused; `permissions_file` with dangerous characters refused,
a safe one used in the command **or in an environment variable**.

### 5. Worker permissions: `WorkerPermissions`

**Purpose.** The workspace's allow/deny rules, in the format the agent can read. The core doesn't
know the rules' syntax: it validates, writes, and describes them only through this contract.

**Signature** (`contracts/worker_permissions.rs`).

```rust
fn rule_format(&self) -> RuleFormat;        // max_rules, max_rule_chars, example (English)
fn guide(&self) -> PermissionsGuide;        // interface texts (Italian)
fn validate_rules(&self, rules: &[String]) -> Result<Vec<String>, ValidationError>;
fn prepare(&self, data_dir: &Path, workspace_id: &str, env_kind: TargetKind,
           allow: &[String], deny: &[String]) -> Result<Option<String>, String>;
```

- `validate_rules`: trim, empty lines and duplicates discarded, typed `Err` (`ValidationError`) for
  the UI and for the model.
- `prepare`: writes (only if it changes) a file in the data folder and returns the path for
  `AutomationRequest::permissions_file`; `None` if there are no rules; `Err` if the result isn't safely
  usable in a command line.
- `guide`: syntax, bypass warning, field placeholders. They're user texts, so in Italian;
  `RuleFormat::example` is read by the model (MCP schema): English.

**Core with the contract.** `validate_worker_rules`, `worker_rule_format`, `worker_permissions_file`
(the `worker_rules.rs` module) work with the workspace's worker integration and with the one indicated
by the task; the Worker page of the settings shows the guide.

**Core without the contract.** An empty list stays empty; a list with rules is refused with
`ErrorCode::PermissionRulesUnsupported` (they would never be applied); `prepare` gives `None`; the
guide is `null` and the interface doesn't show the rules fields.

**Conformance** (`worker_permissions`): complete rule shape; non-empty guide; empty lines discarded;
the example is a valid rule and unchanged by `validate_rules`; without rules `prepare` gives `Ok(None)`.

### 6. Plugin skills: `PluginSkills`

**Purpose.** Interactive sessions guided by a skill (Task Intake, Skill Wizard, Project Setup), which
start only as a Bot (`bot:<id>`, `bots/launches.rs`). The catalogue is the core's (`agents/presets.rs`,
`PRESETS`, texts in `agents/presets/<id>.md`, **in English**: the model reads them).

**Signature** (`contracts/plugin_skills.rs`).

```rust
fn skill_path(&self, skill: &Preset) -> String;  // where the package ships the skill
```

The launch command is no longer here: `InteractiveLauncher` builds it (point 13).

**Whoever declares `plugin-skills` (field `plugin_skills`) must ship in their package the skill of
*every* entry of `PRESETS`**, at path `skill_path`, with content identical to `preset.skill_text()`.
The integration adapts only the *container* (folder, file name, frontmatter the agent requires), never
the skill's text, and must be able to invoke the skill from the first prompt. It therefore requires
`package`.

**Core with the contract.** A Bot with a plugin skill can use the agent. The built-in launches
(`launches.rs`) are only `builtin:<agent_id>`, no entry per skill: no per-skill launch nor "Launch
with…" submenu. The tab's restore command is the interactive one (it resumes the conversation instead
of re-running the skill).

**Core without the contract.** A Bot with a plugin skill and this agent gives the warning `does not
ship the plugin skills` (`bots/resolve.rs`) and the skill isn't applied.

**Conformance** (`plugin_skills`): requires `package`; every skill of `PRESETS` is shipped to
`skill_path` with content identical to the catalogue; no check on the command (it no longer exists).

### 7. User skills: `UserSkills`

**Purpose.** Say where the agent reads personal skills. The app stores the user's skills
(`<app data>/user-skills`, managed by the Skill Wizard preset and the MCP tools
`save_skill`/`list_skills`/`delete_skill`) and syncs them into these folders.

**Signature** (`contracts/user_skills.rs`).

```rust
fn windows_dir(&self) -> Result<PathBuf, String>;       // folder on Windows
fn wsl_home_subpath(&self) -> &'static str;             // relative to the Linux home, straight slashes
```

**Core with the contract.** `user_skills/targets.rs` adds a target for the agent on Windows and in
every distro in use.

**Core without the contract.** The skills aren't copied for that agent.

**Conformance** (`user_skills`): `wsl_home_subpath` non-empty, relative, without backslashes or `..`.

### 8. Usage limits: `UsageLimits`

**Purpose.** The subscription's limit windows (5-hour, weekly).

**Signature** (`contracts/usage_limits.rs`).

```rust
fn limits(&self, target: &Target) -> UsageLimitsReply;  // blocking (network)
fn notice(&self) -> &'static str;                       // reliability notice (Italian)
```

`UsageLimitsReply { state, five_hour, seven_day, message }` with `state` in
`ok | expired | unavailable | disabled | unsupported`.

**Core with the contract.** The `agent_usage_limits` command queries the agent; the `notice` warning
appears next to the usage switch.

**Core without the contract.** State `unsupported`, no notice: the interface doesn't show that agent's
limits. It's the right choice for an agent without a windowed subscription or with limits not reliably
readable.

**Conformance** (`usage_limits`): `notice` non-empty.

### 9. Session usage: `SessionUsageReader`

**Purpose.** Token counts of a session read from the transcript.

**Signature** (`contracts/session_usage.rs`).

```rust
fn session_usage(&self, target: &Target, transcript_path: &str) -> Result<SessionUsage, String>;
```

`transcript_path` comes from the hook event (`HookEvent::transcript_path`) as the path seen by the
agent in the target. The input is untrusted: it must be validated (empty and `..` refused). Blocking
(disk): the core calls it off the main thread. A cache is internal to the integration.

**Core with the contract.** The usage command shows tokens, context, and model.

**Core without the contract.** `Ok(None)`: no data, no error.

**Conformance** (`session_usage`): the paths `""` and `"../x"` are refused.

### 10. Input profile: `InputProfileSource`

**Purpose.** The agent's own keys in the terminal, in declarative form. Today the only event is
`ImagePaste` (paste with no text in the clipboard): instead of Ctrl+V the terminal sends the rule's
sequence.

**Signature** (`contracts/input_profile.rs`).

```rust
fn input_profile(&self) -> InputProfile;   // InputProfile { rules: Vec<InputRule> }
// InputRule { event: InputEvent, env_kind: Option<TargetKind>, send: String }
```

**Core with the contract.** The frontend reads it at startup and resolves it with
`resolveInputOverride`.

**Core without the contract.** Empty profile: the terminal keeps the standard behaviour.

**Conformance** (`input_profile`): `send` non-empty; no duplicated rule per (event, environment).

### 11. Models: `ModelCatalog`

**Purpose.** The models the agent recommends and the rule to recognise a name. The core names no model:
it chooses by *tier* (`ModelTier::Standard` for well-defined work, `ModelTier::Strong` for design,
risky changes, and hard bugs).

**Signature** (`contracts/models.rs`).

```rust
fn suggested(&self) -> &'static [SuggestedModel];  // { id, label, tier }, in order of preference
fn default_model(&self) -> Option<&'static str>;   // None = the agent decides
fn is_valid(&self, model: &str) -> bool;           // the integration's rule for a name
fn available(&self, target: &Target) -> Vec<ModelOption>; // the models the agent offers right now (default: suggested)
```

`available` is the list the chat composer shows: the agent itself reads it (one of its commands, like
`pi --list-models` or `opencode models`, or its cache file or its server, like Codex's
`models_cache.json` and `model/list`) in the tab's environment, so without version names in the code.
The core (`agents/choices.rs`) keeps it in memory for an hour per agent and environment, discards the
names `is_valid` refuses and, if the list is empty, leaves "the agent's default". A `ModelOption` can
have its reasoning levels (`efforts`, with `default_effort`); if they're empty the agent's apply.
`suggested` remains for tier-based choice (workers, bots) and can be empty.

`is_valid` must refuse everything that isn't safe as a single argument of a command line (spaces, `$`,
quotes, backtick, `;`, `|`, `&`, newline, empty). Claude Code accepts aliases and full ids, so it uses
the safe shape (`validate::valid_model`) instead of a closed list.

**Two levels of rule.** Model name validation has two barriers, and they mustn't be confused:

1. **Generic shape** (`validate::valid_model_shape`, core): ASCII with digits, `.`, `_`, `-`, `/`, `:`,
   1-128 bytes, without a leading `-` or `/`, a trailing `/`, or `//`. No shell metacharacter. Applied
   by task spec parsing (`board/spec.rs`), the `pattern` of the MCP tools' schema
   (`MODEL_SHAPE_PATTERN`), and the frontend (`src/lib/model.ts`). It knows nothing about any agent: it
   only discards what could never be a name.
2. **Agent rule** (`ModelCatalog::is_valid`): decides what a model of *that agent* is (`provider/model`
   for OpenCode, alias or id for Claude Code). Applied by task creation and editing, worker settings,
   and `automation_command`.

The agent rule sits **inside** the generic shape: conformance requires that every recommended model
and `default_model` respect it. An agent whose model name doesn't pass the generic shape can't declare
`models` (you extend the shape in the core, you don't work around it).

**What the integration must declare.**

- `suggested`: the models it wants to propose, each with `id` (the name as its command wants it),
  `label` (the name for the user), and `tier`. Declare **at least one model per tier** (`Standard` and
  `Strong`): `tier_models` gives a suggestion per tier only if both are present, and without them the
  MCP tool descriptions stay generic. Order matters within the tier: the first is the recommended one.
- `default_model`: the model to use when nobody chooses one. `None` means the app passes no model and
  the agent decides (it's Claude Code's case).
- `is_valid`: the rule to recognise a name. It isn't a closed list (it would age with every new
  model): it's a rule on the shape, safe as a command-line argument.

**Where it ends up, in the core.** The frontend, the MCP tools, and the preset skills never name a
model: they read the catalogue.

| Where | What it uses |
| --- | --- |
| Settings → Integrations | the `Models` contract among the declared capabilities |
| Task form and Settings → Workspace → Worker | `suggested` as model-field suggestions, `default_model` as placeholder |
| `get_workspace_settings.agents` | `models` (`id`, `label`, `tier`) and `default_model`, from which Task Intake and Project Setup choose the model by tier |
| MCP tools `propose_tasks` / `update_task` | `tier_models`: the names in the `model` field descriptions |
| Task creation and editing, worker settings | `model_is_valid` → `is_valid` |
| Starting a worker | `automation_command` refuses an invalid model; the model is the task's, then the workspace's for the agent (`worker_agents`), then `default_model` |

Models are always **the task's agent's**: a model the agent doesn't accept is refused (`invalid model
for <name>: <model>`) and, changing the agent in the form, the written model is cleared if the new
agent doesn't recommend it.

**Core without the contract.** No suggestion: the model fields have no suggestions, the `model` field
descriptions name no one, and validity is only the safe shape (`validate::valid_model_shape`, the first
level).

**Conformance** (`models`): recommended ids without duplicates, with a label and valid for `is_valid`;
`default_model`, if present, valid; recommended and default inside the generic shape
`valid_model_shape`; `is_valid` refuses names that are empty or have spaces, `$`, quotes, backtick,
`;`, `|`, `&`, a newline; if the agent also declares `automation`, the launch command accepts every
recommended model (Windows and WSL). The architectural test forbids the agent's model names outside its
folder, preset skills included.

### 12. Effort: `EffortLevels`

**Purpose.** The model's reasoning level in an automatic session. The vocabulary is the core's
(`Effort`: `low` | `medium` | `high` | `xhigh` | `max`, in lowercase serde and exported in the
bindings); each agent declares which levels it can apply. Bots and workers request an `Effort`, never a
flag.

**Signature** (`contracts/effort.rs`).

```rust
fn levels(&self) -> &'static [Effort];                    // from the lowest, never empty
fn command_args(&self, effort: Effort) -> Option<String>; // arguments to add to the command line
fn choices(&self, target: &Target) -> Vec<EffortOption>;  // the levels the agent offers right now (default: levels)
```

`choices` is the agent's vocabulary shown in the composer, even wider than `Effort` (`off`, `minimal`,
`ultra`...): Pi declares them once in its module, Claude Code reads them from `claude --help`, Codex
from each model's levels in its cache. Changing with a session open stays limited to the `Effort` enum.

- `command_args` is called only with a level of `levels`. The level's text comes from `Effort::as_str`,
  never from a free string: no values outside the enum end up in the command line.
- `WorkerAutomation::command` adds `command_args(req.effort)` **only if** `effort` is set: with `None`
  the command is identical, byte for byte, to before.
- **Agent without the contract** (or a level it doesn't declare): the start doesn't fail.
  `automation_command` removes the effort from the request, writes a `log::warn!`, and returns the
  warning in `AutomationStart::warnings` (next to the command, in `launch`), so the caller shows it.
  The integration never sees an effort it didn't declare.
- To the frontend: `IntegrationInfo.effort_levels` lists each agent's levels (empty without the
  contract), so the interface hides the selector; the contract also appears among the `capabilities` as
  `effort`.

**Conformance** (`effort`): at least one level, without duplicates; the `automation` contract is
required; each level's arguments are shell-safe and appear in the automation command, on Windows and
WSL.

**Claude Code.** Declares all five levels: `--effort <level>`, at the end of the command (after
`--model`). **OpenCode** doesn't declare it.

### 13. Bot interactive launch: `InteractiveLauncher`

**Purpose.** Open an interactive terminal *from a Bot* (`bots/agent.rs`): agent, model, effort, and
skill are chosen by the Bot and the backend builds the command, never a static string (as it was for
presets, now removed: the plugin skill goes through here).

**Signature** (`contracts/interactive_launch.rs`).

```rust
fn launch(&self, req: &InteractiveRequest) -> Option<InteractiveLaunch>;
fn applies_instructions(&self) -> bool;
// InteractiveRequest { model: Option<&str>, effort: Option<Effort>, skill: Option<LaunchSkill>,
//                      instructions_file: Option<&str> }
// LaunchSkill        { Plugin(&str), User(&str) }
// InteractiveLaunch  { command: String, restore_command: String, env: Vec<(String, String)>,
//                      restore_env: Vec<(String, String)> }
fn is_safe_launch_token(value: &str) -> bool;   // free function of the contract
```

- `command` is typed into the tab's shell: valid in PowerShell, cmd, and bash, and starts with
  `interactive_command()`. It contains model, effort, and skill.
- `restore_command` keeps model and effort but **never the skill**: the tab reopens by resuming the
  conversation, not by re-running the skill (as with preset restore).
- `restore_env` are the variables that the tab restored after a restart puts back on the process when
  `restore_command` isn't enough to preserve the Bot's choices (OpenCode: the model). Never the skill;
  same rules as `env`; empty if the restore command is enough (Claude Code).
- `env` follows the rules of `AutomationLaunch::env` (valid names and values, no duplicates, paths
  already in the target's format); the core prepares them for that tab (`pty/staged_env.rs`).
- **Safe character.** Every value typed in the line (model, skill name) must pass
  `is_safe_launch_token`, the same set as `--model` (`valid_model`: ASCII alphanumeric, `.`, `_`, `-`,
  1-64 characters); otherwise `None`. An agent with its own model rule (`ModelCatalog::is_valid`)
  applies it in addition.
- `None` = request not safely representable: the core shows it as "characters not allowed" and **doesn't
  fall back** on a launch without model or skill.
- **Effort.** The core delivers `effort` only if the agent's `EffortLevels` accepts it; with an agent
  without the contract it removes it and reports it in English among the warnings
  (`bots::resolve::resolve_bot`). Whoever doesn't declare it can therefore ignore it.
- **System instructions.** `instructions_file` is a file written by the app in its data folder (today
  the interactive variant of the engineering standard, for Bots with `work`), already in the target's
  path format: the agent adds it to its system instructions with its documented mechanism, both in
  launch and in restore (`restore_command` or `restore_env`), never as the first prompt. A path that
  doesn't pass `is_shell_safe_path` gives `None`. `applies_instructions` declares whether the agent can
  do it: if it's `false` the core doesn't deliver it, the Bot starts without it and the English warning
  `<name> does not support system instructions: the engineering standard is not applied` ends up among
  the launch warnings.

**Core with the contract.** `bots/launches.rs` (pure) produces the launch menu entries `bot:<Bot id>`
(one per enabled Bot, with the effective agent and a possible block reason in Italian) and, for the
chosen Bot, the ready launch (`BotTabLaunch`). The Tauri commands are `bot_launches` (cheap, no
process) and `bot_interactive_launch`, which the frontend calls with the key of the tab it's about to
open: it validates the tab, resolves the Bot with the workspace agent (or the default), verifies that a
user skill still exists and, if `env` isn't empty, prepares it with `pty::stage_env` so `pty_spawn`
applies it. The agent's readiness in the environment is evaluated by the frontend.

**Restore.** On restart the frontend calls `bot_restore_env` for every tab with `launchId` `bot:<id>`
(`app/botRestore.ts`) before opening it: the backend puts the Bot's `restore_env` back in
`pty::stage_env` (`bots::launches::build_bot_restore`), without reloading the skill. If the Bot no
longer exists or its agent changed, the tab restarts anyway with the saved command and the user
receives a warning (never a silent fallback).

**Core without the contract.** The Bot entry is blocked with `<name> does not support launching Bots.`
and the launch fails with the same message.

**Conformance** (`interactive_launch`): for every combination of model (none and the recommended
ones), effort (none and the declared levels), and skill (none, every plugin skill if `plugin_skills`,
a user skill if `user_skills`) there's a launch; `command` and `restore_command` are shell-safe and
start with `interactive_command()`; without skill they coincide; restore never contains the skill (not
even in `restore_env`); `env` and `restore_env` are valid; the arguments of the declared effort appear
in both lines. Skill names with `$`, `"`, spaces, or empty, and a model like `a b;x` are refused. If
`applies_instructions`, a safe instructions file appears in the launch and in the restore (in the line
or in the environment) and one with `$` is refused.

**Claude Code.** `claude --dangerously-skip-permissions [--model <m>] [--effort <level>]
[--append-system-prompt-file "<file>"] ["/cli-companion-notify:<id>" | "/<name>"]`: no `env`. The flag
is in the CLI's help (`claude --help`, entry `--bare`), adds the file to the default system prompt, and
stays in `restore_command`; the CLI stops if the file doesn't exist.
**OpenCode.** The TUI has no `--model`: the model (validated by `ModelCatalog::is_valid`) passes through
`OPENCODE_CONFIG_CONTENT` with only `{"model":"…"}` (no permissions or starting agent: an interactive
tab keeps the user's configuration). The skill, plugin or user, is the presets' first prompt
(`--prompt "Use the skill tool to load the skill <id>, then follow its instructions."`);
`restore_command` is `opencode --standalone` and `restore_env` repeats `OPENCODE_CONFIG_CONTENT`. The
instructions file goes in the same variable as `{"instructions":["<file>"]}` (v2 documentation
"Instructions": an absolute path is used as written and the configured instructions follow the
`AGENTS.md`). Effort is ignored: OpenCode doesn't declare `EffortLevels`.

### 14. Proxy routing: `ProxyRouting`

With Headroom active (global settings, Windows only) the core knows where the local proxy is but not
how an agent chooses the endpoint of its requests: it asks the contract.

**Signature** (`contracts/proxy_routing.rs`).

```rust
pub struct ProxyTarget {
    pub base_url: String,        // http://127.0.0.1:<port>, without a trailing "/"
    pub openai_upstream: String, // the proxy's effective OpenAI upstream, without a trailing "/"
}

pub trait ProxyRouting: Sync {
    fn proxy_env(&self, proxy: &ProxyTarget) -> Option<Vec<(String, String)>>;
}
```

`proxy_env` returns the environment variables to add to the launch so the agent uses `base_url` (`None`
= not routable: the session starts direct, without warnings). `openai_upstream` is the URL to which the
proxy forwards OpenAI-format requests (the **OpenAI upstream** field of the Headroom settings, default
`https://api.openai.com`): it serves an agent that must recognise its own OpenAI providers to redirect.
Headroom composes the forwarded URL as `<upstream><received path>` (`/v1/chat/completions` →
`<upstream>/v1/chat/completions`), so the upstream has no `/v1`.

**Core.** `headroom::launch_env` resolves the integration from the id and uses
`capabilities().proxy_routing`: without the contract, or with `None`, no change and no warning. If one
of the returned variables is already set in the app's environment, the session starts without the
proxy and with a warning naming it. The core knows no variable name.

**Conformance** (`proxy_routing`): the returned variables have valid names and values like those of
`AutomationLaunch.env` (`is_valid_env_name`, `is_valid_env_value`, without duplicates, so no reserved
`CLI_COMPANION_` prefix) and a `Some` isn't empty.

**Claude Code.** `ANTHROPIC_BASE_URL=<base_url>`. **OpenCode.** Not declared. **Pi.** See reference
integration n. 3.

### 15. Exploration delegation: `ExplorationDelegation`

Automatic workers often run on expensive models and waste tokens exploring the repository. If the agent
can start a cheap, read-only sub-agent, the core suggests entrusting the broad passes to it and keeping
only the conclusions in its own context. The policy (which tasks and with what words) is in the core;
the mechanics remain to the integration.

**Signature** (`contracts/exploration_delegation.rs`).

```rust
pub trait ExplorationDelegation: Sync {
    /// How the worker starts the explorer, as a phrase that completes "To delegate, ...".
    fn explorer_invocation(&self) -> String;
}
```

**Core.** `automation/exploration.rs` appends to `get_task`'s `instructions` (after the skill line and
after the workspace rules) the paragraph `board/prompts/exploration_delegation.md`
(`texts::exploration_delegation`, with `{invocation}` substituted), but only if the task needs it and
`registry::find(&task.agent)` declares the contract. They need it: `review` tasks (always); `plan` tasks
without a skill or with the plugin skill `code-research`; `work` tasks without a skill or with
`bug-fix` or `safe-refactor`. Every user skill and every other plugin skill (`code-answer`, `test-qa`,
`docs-writer`, `git-ops`, `release-prep`, `task-intake`) excludes the paragraph. In practice the Bots
Reviewer, Planner, Researcher, General, Bug Fixer, and Refactorer receive the paragraph. It says not to
delegate the judgement the task requires (reading the diffs in review, finding the cause, choosing the
change, writing spec or code) and to verify the cited lines before a conclusion guides a decision.

**Conformance** (`exploration_delegation`): the invocation isn't empty, is on a single line, and has no
`\r`.

**Claude Code.** "call the Agent tool with subagent_type `cli-companion-notify:explorer`"
(`claude_code/exploration.rs`). The `explorer` sub-agent is a plugin file, `agents/explorer.md` (source
`claude_code/explorer.md`, in English, normalised to LF): model `haiku`, tools `Read, Grep, Glob`. No
Bash on purpose: a Bash call could stop an unattended worker on a permission request. The text enters
the plugin version (`plugin_version`), otherwise Claude Code would cache the old plugin. **OpenCode and
Pi.** Not declared.

### 16. Chat: `ChatBridge`

The Chat view shows a tab's session as a conversation (messages, tool calls with the diff, permissions,
to-do list) next to the terminal, which remains the source of truth. The integration knows how to read
its agent's session (hooks, transcript, local server) and translates it into a neutral model; the core
normalises it, keeps it per tab, and forwards it to the frontend. In the tab's panel the "Terminal |
Chat" selector appears only if the tab's agent declares the contract.

**Signature** (`contracts/chat_bridge.rs`; the exchanged types are in `chat/model.rs`).

```rust
/// The terminal that's about to open (`prepare_launch`): an agent uses it to start a support process.
pub struct LaunchContext {
    pub tab_id: String,
    pub target: Target,
    /// The terminal's starting folder, in the target's format.
    pub dir: String,
    /// The environment the terminal will have (session identity and secret, variables requested by the integration): a
    /// support process inherits it. Contains a secret: never in the logs.
    pub env: Vec<(String, String)>,
}

pub struct ChatContext {
    pub tab_id: String,
    pub target: Target,
    /// The session transcript (path as the agent sees it), if a hook of the tab already indicated it.
    pub transcript_path: Option<String>,
    /// The tab's terminal: the adapter decides what to write, the core only knows where.
    pub terminal: Arc<dyn TerminalInput>,
}

pub trait TerminalInput: Send + Sync {
    fn write(&self, data: &[u8]) -> Result<(), String>;
    /// Writes after `delay`, from another thread (the Enter after a paste).
    fn write_after(&self, delay: Duration, data: Vec<u8>);
}

/// Where the adapter sends the events (from any thread; it's cloned).
#[derive(Clone)]
pub struct ChatSink(/* Arc<dyn Fn(ChatEvent) + Send + Sync> */);
impl ChatSink { pub fn new(f: impl Fn(ChatEvent) + Send + Sync + 'static) -> Self; pub fn emit(&self, event: ChatEvent) }

pub trait ChatBridge: Sync {
    /// What the chat of this agent can do. Stable and pure.
    fn features(&self) -> ChatFeatures;
    /// The `--notify chat` side: reduces the raw stdin of a hook to a compact, already-limited frame
    /// (`None` = nothing to send). Pure and tolerant: malformed stdin gives `None`.
    fn hook_frame(&self, raw: &str) -> Option<serde_json::Value>;
    /// Opens a tab's source; the events go to `sink`. May block.
    fn open(&self, ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String>;
    /// The terminal is about to open: the agent may start a support process (without waiting for it) and request
    /// variables for the shell (name valid for `is_valid_env_name`: no `CLI_COMPANION_*`). By default, nothing.
    fn prepare_launch(&self, ctx: &LaunchContext) -> Result<Vec<(String, String)>, String>;
    /// The launch line that's about to be written into the shell, rewritten to use what `prepare_launch` started.
    /// May wait; by default the line returns as it is.
    fn launch_command(&self, tab_id: &str, command: &str) -> Result<String, String>;
    /// The terminal is over (or the app exits): stops what `prepare_launch` started. Idempotent.
    fn release_launch(&self, tab_id: &str);
    /// Body of `cli-companion --chat-bridge <agent>`, for agents whose session comes out to the app from a
    /// process that stays alive. Returns when the agent closes stdin. By default: error (no bridge).
    fn relay(&self, uplink: &dyn ChatUplink) -> Result<(), String>;
}

/// The bridge process's channel toward the app: a frame to the tab's chat, with the tab's secret, like `--notify chat`.
pub trait ChatUplink {
    /// Sends `frame` and waits for the app to have processed it (or a short timeout). `Err` = app unreachable.
    fn send(&self, frame: serde_json::Value) -> Result<(), String>;
}

pub trait ChatSession: Send + Sync {
    fn snapshot(&self) -> Result<Vec<ChatItem>, String>;
    fn send(&self, command: ChatCommand) -> Result<(), String>;
    /// A frame from a hook of the tab (from `hook_frame`), from any thread and in any order.
    fn on_frame(&self, frame: &serde_json::Value);
    /// `true` = the history already has the outcome of this tool call (id of `ToolCallMark`). May read a file.
    /// By default `false`.
    fn has_outcome(&self, call: &str) -> bool;
    /// Idempotent.
    fn close(&self);
}
```

**The model** (`chat/model.rs`, DTOs exported to `src/bindings/`).

- `ChatItem`: `User`, `Assistant`, `Reasoning`, `Tool` (with `FileDiff`), `Permission`, `Question`,
  `Todo`, `Notice`, `TurnEnd`. Every element has a non-empty `id`: a new `Upsert` with the same id
  replaces it in place, so repeating an event is harmless.
- `ChatEvent`, the same type from the adapter to the hub and from the hub to the frontend: `Snapshot`
  (replaces the list), `Upsert`, `AppendText` (streaming text of `Assistant`/`Reasoning`), `Remove`,
  `Closed` (the source ended, the list stays readable), `DialogChanged { open }` (from the hub only: a dialog of
  the agent opened or ended; ignored if it comes from an adapter).
- `ChatCommand` (Rust only, from the core to the session): `Send`, `Interrupt`, `ReplyPermission`,
  `ReplyQuestion`.
- `ChatFeatures { permission_reply, question_reply, interrupt, types_in_terminal }`: what can be done from the
  chat; the core refuses the commands the agent doesn't declare, the UI disables them. `types_in_terminal` says that
  messages and commands are keystrokes in the agent's terminal: the hub then refuses them while a dialog is open.
  Declare `false` only if they travel another way (a server, a bridge), where they can't answer a dialog.

**Core.** `chat/hub.rs` (`ChatHub`, a Tauri-managed state) keeps one chat per tab:

1. `chat_open` (`chat/commands.rs`, on the blocking thread) resolves the agent with `registry::find`,
   refuses whoever doesn't declare the contract, derives the `Target` from the tab's workspace (it needs
   a live terminal), and calls `ChatBridge::open` **without holding the hub's lock**. Right after it
   reads `ChatSession::snapshot`; the first event on the `Channel` is always a `Snapshot`. A second
   opening of the same tab with the same agent replaces the channel and re-sends the `Snapshot` without
   reopening the session; with another agent it closes the previous session first.
2. The adapter's events (`ChatSink::emit`, any thread) go through `chat/state.rs` (`ChatState::apply`,
   pure logic): it normalises, discards what changes nothing (an equal `Upsert`, an `AppendText` on an
   unknown id), and returns the events to forward.
3. `chat_send`, `chat_interrupt`, `chat_reply_permission` validate and reach `ChatSession::send` as a
   `ChatCommand`, on the blocking thread. A reply to a permission passes only if the permission is still
   `Open` and the decision is among its `options`; if the card is the hub's (below) the reply goes to the
   waiting hook, never to the session.
4. `chat_set_view` tells the hub whether the tab shows the chat or the terminal (the frontend calls it
   at every view change; the default is the terminal).
5. `chat_close` and the end of the tab's terminal (`pty/mod.rs`) call `ChatSession::close`; app exit
   closes all the chats too. After closing, the commands fail.

**Limits applied by the hub** (`chat/limits.rs`): at most 1000 elements per tab (the oldest leave with
a `Remove`), 64 KiB per text field, 128 KiB per a file's diff, 50 diffs per tool, 100 to-do entries,
100 resources per permission, 20 fields per question, 50 choices per field, ids of at most 128 bytes, 16 KiB per a user
message. Text is cut on a character boundary and the element carries `truncated`; an `AppendText` that
would exceed the limit becomes an `Upsert` of the whole element with `truncated`, then the subsequent
deltas are ignored. The adapter shouldn't worry: it emits the full text and that's it.

**Conformance** (`chat_bridge`): `features()` is stable across two calls and the contract requires
`hook-events` (the frontend recognises the tab's agent from its events, and the selector depends on
that). The `FakeIntegration` implements the contract with `FakeChat` (`agents/testing_chat.rs`): the
hub tests drive the sink and read the received commands.

**Questions** (`chat/question.rs`, `chat/hub/asking.rs`). A `Question` item carries a `QuestionRequest` and its
state: `Open`, `Answered { reply }`, `InTerminal`, `Expired`. There are three cases:

- The agent can't receive an answer from the chat: `question_reply: false`, and the adapter emits
  `ChatItem::terminal_question(..)`, which says what is asked and leads to the terminal.
- The answer returns from a hook: send the `question` event (see `HookEvents`). The hub publishes the card and
  holds the hook, with the rules of the permissions below (chat in view, same agent, `question_reply`), for at
  most `QUESTION_WAIT`. If the chat's source also sees the call, use `question_card_id(<call id>)` for its item:
  both update the same card, and an answered card is never reopened.
- The answer goes through the agent's server: emit the item as `Open` and handle `ChatCommand::ReplyQuestion`
  in `ChatSession::send`. When the server accepts the answer, update the card with `QuestionState::answered`,
  which removes the secrets.

The core validates request and reply (`chat/question_rules.rs`); the adapter only translates. Mark as `secret`
a field that looks like a password or a token: its value reaches the agent but is removed from the card.

Rules for an adapter that answers through a server:

- *All or nothing.* Emit the item as `Open` only if you could read every field and `check_request` accepts it.
  Otherwise emit `ChatItem::terminal_question(..)`: the chat must not send an answer to something it didn't
  show. `agents/form_values.rs` (fields, options, typed values) and `agents/mcp_form.rs` (schemas of the MCP
  servers) do the translation and are shared: use them instead of writing it again.
- *Closed elsewhere.* When another client answers, the turn ends, or the connection drops, close what is
  still open: `ChatItem::expire()` leaves the card readable, and a question left to the terminal
  (`is_left_to_terminal()`) is removed. After a reconnection show only what the server still has pending.
- *Unknown requests.* Don't drop them and don't approve them: emit a `Notice` with the name of the request and
  a terminal question.
- *Consents* (a command, a file change, extra permissions, a tool of an MCP server) are `Permission` items, not
  questions. Offer only the decisions the request admits. If `permission_is_shown_whole` says the content
  doesn't fit, or a part of it has an unknown form, offer only `Reject`.

The terminal pane opens by itself when the agent waits and there's no card to answer. With `types_in_terminal` it
follows the dialog the hub knows to be open, and closes only when that dialog is over. Otherwise it opens on the `needs-input`
hook, or on a terminal question of the turn in progress for an agent that has no such hook
(`hasTerminalQuestion` in `src/lib/chatQuestions.ts`).

What is answered from the chat and what goes to the terminal pane, agent by agent:

| Agent | Answered from the chat | Terminal pane |
| --- | --- | --- |
| Claude Code | permissions, `AskUserQuestion`, plans, simple MCP forms, the questions of a worker | MCP forms with other fields or with an address to open; every dialog when the chat isn't in view |
| OpenCode | permissions, forms with declared fields (table in its section) | forms with a field the chat can't show or check; every form if the server lacks the `form` routes |
| Pi | nothing (Pi has no permissions) | every dialog of the extensions |
| Codex | commands, file changes, extra permissions, old approvals, MCP tools, `requestUserInput`, simple MCP forms (table in its section) | MCP requests with other modes, fields or metadata; unknown requests |

**Permissions from hooks** (`chat/permissions.rs`, waits in `chat/held.rs`). An admitted `permission-request` first reaches the
frontend and automation as `needs-input` (orange dot, "Needs you"), then `IpcHandler::permission_request`,
which calls `ChatHub::ask_permission` from the connection's thread. If the tab's chat is open with the
same agent, declares `permission_reply`, and is in view, the hub publishes a `Permission` card (id
`permission:hook:<n>`, options `Once`/`Reject`, never `Always`) and waits for the click; otherwise it
answers immediately without a decision. The request is held only if the agent's hook can receive the
decision (`HookEvents::permission_output` gives a line): for an agent whose hook doesn't receive it
(OpenCode: the plugin ignores the outcome) the card comes from the chat's source, and a second card for
the same request would be confusing. With permissions from Telegram turned on and the window not in the
foreground, the request is also announced to the `RemoteApprover` (`chat/remote.rs`) and held even
without a chat in view; when the window returns to the foreground, requests without a visible card are
released to the terminal. The first answer wins. The wait ends without a decision on switching to the terminal, on
closing the chat or the tab, at the end of the source, after 280 s (`PERMISSION_WAIT`), or when the hook
closes the connection; the card becomes `in-terminal` (the agent shows its dialog) or `expired` (the
hook no longer waits). `Deny` reaches the agent with a `message`. Given a decision, automation treats
it like Enter in the terminal and the frontend brings the tab back to "working". Held requests together
are at most 8 (each occupies a channel connection). The `needs-input` of the dialog that appears after
release is a duplicate and is dropped (the gate reopens its 60 s window on release).

**Hook frames.** For agents that talk with hooks there's a second event on the channel, `chat` (`<exe>
--notify chat <agent_id>`): the client passes stdin to `ChatBridge::hook_frame` and sends the frame in
`NotifyPayload.chat`, without waiting for an answer and without ever failing (a lost frame mustn't make
"hook failed" appear in the TUI). The server sends it neither to the frontend nor to automation: the
hub delivers it to `ChatSession::on_frame` of the tab's open chat, if there is one and if the agent
matches. The hub also remembers the last `transcript_path` seen in any admitted hook of the tab and
passes it in `ChatContext.transcript_path` on open (it forgets it with the terminal).

**Launch with a support process** (`chat/launch.rs`, `chat/launch_book.rs`). An agent that reads the
session from a separate process (OpenCode's local server, which its TUI also connects to) must have it
before the terminal and rewrite the launch line with its address. Four steps, all neutral for the core:

1. the frontend announces the launch (`chat_stage_launch(agent_id, tab_id)`) before opening the terminal
   of a built-in or restored launch; Bots announce it from the backend (`bot_interactive_launch`,
   `bot_restore_env`). An agent without chat has nothing to prepare and the announcement does nothing;
2. `pty_spawn` (`pty/mod.rs`) asks the agent to prepare (`prepare_launch`) with the environment the shell
   will have (session secret included: the support process sees what the agent sees); the variables the
   agent returns go into the shell's environment, validated like those of `staged_env`. An error doesn't
   stop the terminal: it starts without chat and `open` reports the reason. The same if a variable isn't
   allowed (reserved name like `CLI_COMPANION_*`, value with control characters): the core logs only the
   name with `log::warn!`, stops what the agent started, and discards the preparation, so the line stays
   the original one and the chat reports the reason. A reserved name in the agent's code is therefore an
   error to catch in the tests: every integration proves that its variable names pass
   `is_valid_env_name`;
3. before writing the line into the shell, `TerminalView` passes it to `chat_launch_command(tab_id,
   command)` (`ChatBridge::launch_command`): the line saved in the session for restore stays the original
   one, because the address changes at every launch. If the agent doesn't answer or fails, the original
   line is written;
4. at the end of the shell flow (`close_tab`) or on app exit, `release_launch` stops the process.

`LaunchBook` remembers which tabs announced a launch and which agent prepared them, to call the right
agent in steps 3 and 4. A tab without announcement (shell, custom launch, worker) doesn't change.

**Bridge process** (`cli-companion --chat-bridge <agent>`, `ipc::run_chat_relay`). For an agent that
already has its own code inside the terminal (an extension) and wants to tell the chat what's happening
continuously, without that code opening sockets toward the app (in WSL the distro's loopback isn't the
app's). The extension launches the bridge as a child with stdin and stdout piped; the bridge is an exe of
the app's host (in WSL it's started by interop, like `--notify`) and sends its frames with the
`ChatUplink` the core gives it (`ChatBridge::relay`). Outside a cli-companion terminal (no valid tab or
secret) it exits immediately with 0. The core doesn't know what passes: the frames reach the
`ChatSession::on_frame` of the open chat, which validates them.

**Writing into the terminal.** The adapter cleans the text with `pty::keys::sanitize` (no ESC or control
characters), pastes it with `pty::keys::paste` (bracketed paste: the first character is never a
shortcut), and gives the Enter with `write_after(SUBMIT_DELAY, ..)`, because a TUI can read a `
` that
arrived with the text as part of the paste. Declare `types_in_terminal: true`: the hub never calls `send` for a message,
a model, an effort, or a mode while a dialog is open.

**Current state.** Claude Code declares the contract (`agents/claude_code/chat/`, source: hooks and
transcript); OpenCode too (`agents/opencode/chat/`, source: the tab's private server, see its section);
Pi too (`agents/pi_agent/chat/`, source: the extension and a bridge process, see its section 15); the
others don't (`chat_bridge: None`) and the selector doesn't appear for them. The notes that follow, up to
the procedure, describe Claude Code; OpenCode and Pi have their section further on (different source
from hooks).

- *How.* The plugin adds the hook `--notify chat claude-code` (same exec form and `timeout: 10`, no
  matcher) on `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `Stop` (second hook
  in the group, after `finished`), `StopFailure`, `TaskCreated`, `TaskCompleted`, and `MessageDisplay`;
  only the last is `async` (it fires at every group of lines of the response and mustn't slow the TUI).
  `frame.rs` (client) limits every field and converts `structuredPatch` into a unified diff; `mapping.rs`
  (app) produces elements with stable ids and idempotent upserts (a Pre arriving after its Post doesn't
  regress the tool; `MessageDisplay` recomposes by `message_id` even out of order; `Stop` has the final
  text). The history is read once, on open, from the JSONL transcript (last 32 MiB, broken or unknown
  lines skipped); there's no continuous read because `MessageDisplay` already carries the text.
- *What's lost.* Token streaming (text arrives by whole lines), live reasoning (it appears only in the
  history, if the transcript contains it), sub-agents' internals (their Task/Agent call is visible).
- *Permissions.* `PermissionRequest` has `timeout: 300` and, with the chat in view, becomes an Allow /
  Deny card (`permission_reply: true`). In Terminal view the TUI's dialog appears immediately, as
  before. Interactive tabs start with `--dangerously-skip-permissions`: the cards serve especially the
  workers with `--permission-mode`.
- *Questions.* `AskUserQuestion` and `ExitPlanMode` have a second `PreToolUse` hook, `--notify question
  claude-code` with `timeout: 1810`; its matcher keeps every other tool out of the long wait. `Elicitation` has
  the same hook. `PreToolUse` and not `PermissionRequest`, because only the first delivers the answer without
  the dialog appearing, also in `--dangerously-skip-permissions`. Verified on 2.1.352: a plan sent back with
  `deny` stays in plan mode and the agent reads the note; Esc during the wait closes the hook and the card
  expires. The answers of `AskUserQuestion` are `{"<question>": "<label or text>"}`, several joined with a
  comma (a label that contains one is quoted). When the history is reread, questions and plans come back with
  their answer from the transcript. The forms of the MCP servers don't: the transcript has no trace of them.
- *Open dialogs* (`tool_calls.rs`, `chat/outcomes.rs`; verified on 2.1.353). `PreToolUse` has the call's id,
  `PermissionRequest` doesn't: the two are matched by a fingerprint of tool and input. A "No" or Esc in the terminal
  fires no hook, but the transcript gets the `tool_result` of the call at once (a sub-agent's is in its own file,
  `subagents/agent-<id>.jsonl`). `UserPromptSubmit` also fires for a message queued with the dialog still open, so it
  proves nothing. A message pasted on an `AskUserQuestion` dialog is submitted as its answer.
- *WSL.* The hooks run via interop like the others and the transcript is read from `\wsl.localhost`. If
  the transcript isn't readable (invalid path, missing file) the chat shows a warning and works from the
  hooks alone.

### 17. Startup dialogs: `StartupDialogs`

Some agents ask something in their terminal before the session starts, when no hook can report it yet
(for example whether the folder is trusted). The core watches the start of every session that has a chat
and, with this contract, shows the question as a card in the chat. Without the contract, or when the
dialog isn't recognised, nothing breaks: the chat shows the real terminal and the user answers there.

**Signature** (`contracts/startup_dialogs.rs`).

```rust
pub trait StartupDialogs: Sync {
    /// Reads the screen (one entry per row, from the top). Pure. `None` if nothing is recognised for certain.
    fn read_screen(&self, screen: &[String], ctx: &StartupContext) -> Option<StartupScreen>;
    /// Has the agent already recorded a positive answer to `dialog`, according to its files? `None` = unknown.
    fn already_accepted(&self, dialog: &StartupDialog, ctx: &StartupContext) -> Option<bool>;
    /// The keys that bring the selection closer to entry `choice` (an index in `dialog.choices`).
    fn keys(&self, dialog: &StartupDialog, choice: usize) -> StartupKeys;
}
```

**Rules.**

- *Recognise only for certain.* A `StartupDialog` drives buttons that press keys. Return it only if it is
  still open (the last thing on the screen), with exactly one selected entry, every entry known, and its
  subject equal to what the tab expects (`ctx.dir`). Another version or language of the agent gives
  `None`, never a guess. `selected` is the entry selected on the screen now.
- *Say what it implies.* `title`, `subject`, `explanation`, and the labels are shown to the user, in
  Italian. `ends_session` marks an answer that makes the agent exit.
- *One key at a time.* `keys` returns `Move` (one position, never an Enter) or `Confirm`, and `Confirm`
  only when `selected == choice`. The core reads the screen again after every `Move` and recognises the
  dialog again before every key.
- *Never answer for the user.* An answer always comes from a click. `already_accepted` only reads the
  agent's files; `Some(true)` means that what's on the screen isn't an open question, so no card appears.
  It can block (disk, WSL): the core calls it once per dialog, off the main thread.
- *Exit.* `StartupScreen::Ended` reports that the agent left without starting, with the reason.
- The screen can contain anything the user has in the terminal: never log it, never store it.

**What uses it.** `chat/startup.rs` (the state of a start) and `chat/hub/startup.rs` (the answer, the
refusal of messages while it waits); see "A session that stops before it starts" in
[DESIGN.MD](../DESIGN.MD).

**Claude Code.** `agents/claude_code/startup_dialogs.rs` recognises the confirmation of a new folder,
checked against CLI 2.1.352. The selected entry is "No, exit", so a bare Enter would close the session.
No hook fires before the answer; `SessionStart` follows within a second. With fewer rows the dialog first
loses its blank lines, then takes a compact form, with a shortened path below the keys. After a refusal the dialog's text stays on the
screen above the exit message. `trust.rs` reads `.claude.json` (in `CLAUDE_CONFIG_DIR` if set, otherwise
in the home folder; in WSL the distro's own) and never writes it. A missing or malformed file means
"unknown".

**OpenCode, Pi, Codex.** Not declared: their dialogs, if any, are answered in the terminal pane.

### 18. Assistant: `AssistantRuntime`

The app's assistant is a process of an agent without a terminal, which answers one question after another over stdin
and stdout, one message per line. The integration prepares the command and leads the dialogue; process, conversation,
tools and confirmations belong to the core (`assistant/`). Without the contract the agent can't be the assistant, and
the panel says so if no active agent can.

**Signature** (`contracts/assistant.rs`).

```rust
pub trait AssistantRuntime: Sync {
    /// The session's command. It may write files in `setup.files_dir`; no secret on the command line.
    fn prepare(&self, setup: &AssistantSetup) -> Result<Command, String>;
    /// The dialogue of a new session. Pure: no file, no process.
    fn dialogue(&self, setup: &AssistantSetup) -> Box<dyn AssistantDialogue>;
    /// Whether the detected version can be the assistant. Asked only when a session doesn't start.
    fn supports(&self, version: Option<&str>) -> bool { true }
}

/// One per session: it remembers what the protocol wants repeated (ids of the conversation, of the answer).
pub trait AssistantDialogue: Send {
    /// The lines written as soon as the process starts; `AssistantSignal::Ready` follows.
    fn opening(&mut self) -> Vec<String>;
    /// The line with a question.
    fn question(&mut self, text: &str) -> String;
    /// The line that interrupts the answer and keeps the session alive. `None`: not possible yet, it will
    /// come out of `read` as `AssistantSignal::Send`.
    fn interrupt(&mut self) -> Option<String>;
    /// The line with the outcome of an `AssistantSignal::ToolCalled`.
    fn tool_answer(&mut self, call: &str, outcome: Result<&str, &str>) -> Option<String> { None }
    /// The lines that remove what the agent saved of the conversation, before the process is closed.
    fn farewell(&mut self) -> Vec<String> { Vec::new() }
    /// Translates a line of stdout. An unknown line says nothing.
    fn read(&mut self, line: &str) -> Vec<AssistantSignal>;
}
```

**Rules.**

- *Only the app's tools.* The session must have the tools of `setup.tools` and nothing else: no shell, files, web,
  other MCP servers, hooks, or instructions of the user or the projects. An agent that can't guarantee it doesn't
  declare the contract.
- *Two ways to give them.* Through the app's MCP server (`setup.exe --mcp`), which runs them by itself; or through the
  agent's own protocol: emit `ToolCalled` and the core runs the tool, with the same checks, and gives the outcome to
  `tool_answer`.
- *Prove it.* Emit `ToolsVerified` only after reading it from the session itself, never because the command asked for
  it: the core serves no call before it. `AssistantSignal::of_tools` compares a list with the expected one. A tool or
  server more is `UnexpectedTools`, and so is a list that can't be read; one missing is `MissingTools`.
- *The user's own sign-in and model.* Use the CLI as the user has it. Don't ask for keys.
- *Nothing left behind.* The app promises that the conversation ends with it: use the agent's option for sessions that
  aren't saved, or remove them in `farewell`.
- *Say what went wrong.* Translate sign-out, exhausted plan and unavailable service into their `AssistantTrouble`,
  and a version that can't isolate the session into `Outdated`. Never log a line: it carries the conversation.
- `read` does no I/O; it only updates the dialogue. Answer every request of the agent, with an error if there is nothing
  to say: an unanswered one hangs the turn. Every question ends with one `TurnEnded`, an interrupted one too.

**Claude Code.** `agents/claude_code/assistant.rs` uses `claude -p` with `stream-json` in both directions, checked
against CLI 2.1.353. `--tools ""`, `--restricted`, `--strict-mcp-config`, `--setting-sources ""` and
`disableAllHooks` leave only our MCP server; `--permission-prompts none` denies the rest; `--no-session-persistence`
keeps the conversation off the disk. The `init` line of every turn lists the real tools. A fast model with low effort,
because questions are short and readiness matters.

**OpenCode.** `agents/opencode/assistant.rs` uses `opencode acp` (Agent Client Protocol), checked against 2.6.6.
`OPENCODE_CONFIG_DIR` replaces the user's configuration folder with one of ours, so plugins, MCP servers, agents and
instructions of the user aren't there; only the model and the providers are read back from the user's files and passed in
`OPENCODE_CONFIG_CONTENT`. The agent `companion` denies every action except our tools. The proof comes from our plugin
(`assistant.ts`): its `context` hook runs before every request to the model with the exact tools it gets, and writes them
in the session's title, the only text of a plugin that reaches an ACP client. Two traps: OpenCode caches the tools of an
MCP server until its configuration changes, hence the `CLI_COMPANION_TOOLS_ID` variable; and it saves every session in the
database that also holds the sign-ins, so a temporary database isn't possible and `farewell` deletes the session (the
opening deletes those left by a crash). A provider that exists only through a plugin of the user isn't available.

**Pi.** `agents/pi_agent/assistant.rs` uses `pi --mode rpc --no-session`, checked against 1.10.0 (the first 1.0
releases lack `--no-mcp` and don't start). The `--no-*` options
remove built-in tools, extensions, MCP servers, skills, context files and project settings. Our extension (`assistant.ts`,
loaded by path) speaks to the app's MCP server, registers its tools under their own names, blocks every other call, and
reports the active tools with `ctx.ui.setStatus` when each answer starts. `builtin:llama.cpp` stays, for local models. A
provider that exists only through an extension of the user isn't available. An error of the service arrives in
`message_end`, not in `agent_settled`: the dialogue remembers it.

**Codex.** `agents/codex/assistant.rs` uses `codex app-server` over stdio with an ephemeral conversation, from 0.179.
Not through MCP: whatever its configuration, a normal conversation keeps commands, files and sub-agents.
`thread/start` with `isolatedDynamicTools` (experimental) gives the model only the `dynamicTools` we list, which Codex
asks the app to run with `item/tool/call`. It requires `experimentalApi`, `ephemeral`, `environments: []` and both
`baseInstructions` and `developerInstructions`; `features.hooks=false` turns off the user's hooks. An older version ignores the field, so the proof is the field repeated
in the response; besides, any item of an answer that isn't text, reasoning or one of our tools ends the session.

## Step-by-step procedure

1. **Read the reference integration.** `agents/claude_code/` has one file per contract (`package.rs`,
   `hook_events.rs`, `resume.rs`, `automation.rs`, `permissions.rs`, `plugin_skills.rs`, `skills.rs`,
   `usage_limits.rs`, `session_usage.rs`, `input_profile.rs`, `models.rs`, `effort.rs`,
   `interactive_launch.rs`, `proxy_routing.rs`, `exploration.rs`, and `chat.rs` if it declares chat) plus
   detection in `mod.rs`. Copy the *structure*, not the details.
2. **Study the agent.** For every contract you want to declare, write down how the agent implements it
   and *where you read it* (official documentation, not memory). What isn't documented is verified by
   hand before writing it into the code (see point 8).
3. **Create the folder `src-tauri/src/agents/<name>/`** with `mod.rs`: a unit struct
   (`pub struct MyAgent;`), the constants (`AGENT_ID`, interactive command, the agent's own names), and
   `impl AgentIntegration`. `capabilities()` lists **all** the fields: `Some(self)` for the implemented
   contracts, `None` for the others. One file per contract, with the file's tests at the bottom.
4. **Detection.** `detect` uses `target.run_timeout(.., DETECT_TIMEOUT)` and `parse_version`; on WSL
   resolve the absolute path with `resolve_wsl_command_cached` (discards the Windows programs visible
   from WSL's `PATH`). The absolute path serves all subsequent commands.
5. **Package.** Generate the files (hooks → `--notify <event> <id>`, MCP server `cli-companion` → `<exe>
   --mcp`, preset skills) purely; compute the version from everything it generates; implement
   installation, state, and removal with the agent's commands or configuration files. Idempotent:
   reinstalling mustn't leave residue (see `remove_obsolete_skills` in Claude Code). Writing into the
   user's configurations requires a marker to recognise what you wrote, and removal must touch only
   that.
6. **Events, resume, automation, permissions, presets, ...** in whatever order you need. Everything that
   ends up in a command line is untrusted: validate and refuse (`None`) instead of escaping.
7. **Register the integration**: `mod <name>;` in `agents/mod.rs` and a line in `INTEGRATIONS` of
   `agents/registry.rs`. The registry is the only place where the core names agents. The order is the
   one in which the integrations are shown and the first is the fallback when there's no choice (no
   `integrations.json` and no package installed): add it *after* the existing one. Registering it isn't
   enough for the user to use it: they enable it from Settings → General → Integrations (and can make it
   the default). Then declare the agent to the architectural tests: a line in `INTEGRATIONS` of
   `agents/architecture.rs` (folder, id, commands, the agent's own hook values like notification types)
   and one in the one in `tests/architecture.test.mjs`. Without the Rust line the test fails ("the
   folders of agents/ and INTEGRATIONS must coincide").
8. **Run the conformance tests.** `cargo test conformance` verifies every declared contract on its own.
   There's nothing to register in the suite. Then add each contract file's tests (main cases, edges,
   failures).
9. **Manual verification** on a real installation (dev: `npm run tauri dev`):
   - Settings → General → Integrations: the card appears, with the declared capabilities; it detects
     version and path on Windows and in a WSL distro; enabling it and making it the default works (and
     disabling it asks for confirmation); "Install", "Update", and "Remove" work and bring the state to
     "Ready" only with an up-to-date package; "Test notification" succeeds.
   - Built-in launch `builtin:<id>`: the agent starts in the tab; at turn end sound and ✓ arrive; a
     permission request gives ❗.
   - App restart: the tab resumes the conversation (if `session_resume`).
   - A worker: a queued task starts with the automation command, the agent calls `get_task`, delivers
     with `complete_task` (if `automation`). Try both choosing the agent in the workspace (Settings →
     Workspace → Worker) and in the task alone (the **Agent** field), and with the agent not ready
     (package not installed): the task stays queued with "Waiting" and starts as soon as it is.
   - Models (if `models`): the suggestions appear in the task form and the worker settings; a
     recommended model really starts; an invalid name is refused; `get_workspace_settings` (from an
     Intake) lists the agent with its models and its readiness.
   - Permissions: allow/deny rules respected in a worker (if `worker_permissions`), set per agent in the
     workspace settings.
   - Plugin skills: each of the three default Bots (Intake, Project Setup, Skill Wizard), with the agent
     fixed to yours, starts and loads the skill.
   - Every "to verify" entry of your analysis from point 2.
10. **Document.** Update `README.md` only if it's useful to the user (installing the agent) and
    `docs/DESIGN.MD`, `agents/` section, with a subsection for your integration. This guide changes only
    if a contract changes.
11. **The architectural test must stay green** (`cargo test architecture`, `npm test`): if it fails you
    wrote the agent's name outside its folder. The message indicates file and line. The test reads only
    production code: comments, `#[cfg(test)]`/`#[test]`, and the modules declared `#[cfg(test)] mod x;`
    excluded (Rust); comments and `*.test.*`, `__tests__`, `fixtures` files excluded (frontend). It looks
    for the agent's module (only `mod.rs` and `registry.rs` of `agents/` can declare it), the strings
    containing its id, and the strings equal to its commands. Move the detail inside a contract (or, if
    the contract isn't enough, extend it: see below).

### When a contract isn't enough

Don't add an `if agent == "..."` in the core. Extend the contract (or add one): a file in `contracts/`,
a field in `Capabilities` (and in `declared()` and `Capability`), the test in `conformance.rs`, the
implementation in the existing integrations (even `None`), and the `FakeIntegration`. Then update this
guide.

Two real cases, both emerged with OpenCode and solved this way (not with an `if`):

- **The model name's shape is delegated to the integration.** OpenCode's models are `provider/model`
  (sometimes `provider/a/b` or with `:tag`), and the old generic barrier (`[A-Za-z0-9._-]`, no `/`)
  refused them before the agent even saw them. The core now has only a wide, safe shape
  (`valid_model_shape`) and leaves the real rule to `ModelCatalog::is_valid` (see section 11).
- **A launch may need the environment.** OpenCode has no flag for model and agent in the TUI: it's
  configured with environment variables, and typing them in the command line would require a different
  syntax for PowerShell, cmd, and bash. `WorkerAutomation::command` now returns an
  `AutomationLaunch { command, env }` and the core sets the variables on the tab (section 4).

## Final checklist

- [ ] `agents/<name>/` has one file per contract, all the `Capabilities` fields listed, no `Default`.
- [ ] Stable `id`, `[a-z0-9-]`; registered in `registry.rs` (one line).
- [ ] The agent's name doesn't appear outside its folder (architectural test green, Rust and frontend).
- [ ] `detect` works on Windows and WSL, with a timeout, and doesn't mistake a Windows program for a
      Linux one.
- [ ] Package: `files` and `version` pure and stable; install/uninstall idempotent and without residue;
      hooks on `session-start`, `finished`, `needs-input` (and `permission-request`/`question`/`session-end` if the
      agent has them); MCP server `cli-companion` with `--mcp`.
- [ ] If you declare `plugin_skills`: the skill of *all* the `PRESETS` entries is in the package, text
      identical to the catalogue, invocable as the first prompt.
- [ ] If you declare `automation`: every `PermissionMode` mapped; the MCP server is usable without
      prompts; untrusted prompt, model, and path refused; any `env` with valid names and values, paths
      already in the target's format.
- [ ] If you declare `interactive_launch`: model and skill name pass `is_safe_launch_token` (or the
      agent's rule) and, if not safe, `None`; `restore_command` never with the skill; any `env` with valid
      names and values; `applies_instructions` true only if `instructions_file` reaches the agent both at
      launch and at restore (otherwise `false`: the core warns).
- [ ] If you declare `models`: `is_valid` refuses what isn't safe as an argument; at least one recommended
      model per tier (`Standard` and `Strong`), with a label; valid `default_model` (or `None`); the model
      names stay in the agent's folder.
- [ ] Package `version` stable (changes only if what you generate changes) and `detect` time-limited:
      the per-environment readiness depends on them, so whether the agent's tasks start or wait.
- [ ] Shown with the integration enabled (registering it isn't enough): card in Integrations, launch
      `builtin:<id>`, and for every declared contract the corresponding entry (Bot with plugin skill with
      `plugin_skills`; tasks' **Agent** field and workspace agent choice with `automation`).
- [ ] If you declare `worker_permissions`: the `RuleFormat` example is valid; `prepare` writes only if it
      changes.
- [ ] If you declare `chat_bridge`: you also declare `hook_events`; `features()` stable; the session emits
      elements with a stable `id` (a repeated `Upsert` replaces, doesn't duplicate) and `close()`
      idempotent.
- [ ] If you declare `startup_dialogs`: tests on real screens (also with few rows, a wrapped path, another
      folder, an unknown text, after a refusal); `Confirm` only on the selected entry; no writes to the
      agent's files.
- [ ] If you declare `assistant`: the tools listed by a real session are exactly `setup.tools`; tests on real lines
      (answer, interruption, sign-out, limit, a tool too many, a missing list).
- [ ] User texts in Italian, model-read texts (skills, presets, rule examples, RPC errors) in English.
- [ ] No user string interpolated into a shell: prompt, model, and path validated, hook input parsed
      tolerantly.
- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run lint`,
      `npm run typecheck`, `npm test` (see [CONTRIBUTING.md](../../CONTRIBUTING.md) for the commands and
      the note on `WSLENV`).
- [ ] Manual verification of the procedure (point 9) done on a real installation.
- [ ] `docs/DESIGN.MD` updated.

---


## Reference integration n. 2: OpenCode

OpenCode (`src-tauri/src/agents/opencode/`) is the second real integration. It was born as a design
exercise on the official documentation and then written and tested: this section documents **what
exists**, and for every point the exercise had left **[to verify]** it says the tested outcome. It
serves as an example of an agent very different from Claude Code: no plugin marketplace, configuration
in files and environment variables, no transcript on file.

Checks done on **OpenCode v2.0.30, Windows** (see "What was verified and what wasn't" at the bottom).
Legend: **[tested]** = seen working on that installation; **[limit]** = known and accepted limit;
**[not verified]** = covered only by unit tests.

### Versions: only 2.x

The installation page distinguishes OpenCode V1 and V2 (same executable). v2 changed the configuration
format (`permissions` rules as arrays of `{action, resource, effect}`, `mcp.servers`, `plugins` as an
array) and the plugin API (`setup(ctx)` with `ctx.mcp`, `ctx.skill`, `ctx.event`, `ctx.session`). The
v1 format is still accepted and migrated by v2, but the v1 plugin API is different. For this reason the
integration supports **only 2.x**: `detect` reports any version (the card shows it), but `install`
refuses a version other than 2 (`OpenCode 1.14.3 is not supported: version 2.x is required`) and,
without a package installed for a supported version, the integration is never `Ready`.

### Core

- `id()` → `"opencode"`, `display_name()` → `"OpenCode"`.
- **Executable** [tested]. On Windows `opencode` is the npm shim `opencode.cmd`, which launches
  `node_modules\@opencode\cli\bin\opencode.exe`; `opencode --version` prints `opencode v2.0.30`
  (`version.rs` skips the name and the `v`). Detection uses `run_timeout(.., DETECT_TIMEOUT)`. **WSL**
  [not verified]: on the dev PC there's no native installation in the distro (the Windows shim visible in
  WSL's `PATH` is discarded by `resolve_wsl_command_cached`, as it should be), so the WSL paths are
  covered only by unit tests.
- `interactive_command()` → `opencode --standalone`. See below why the flag is essential.

### Shared service and `--standalone`

This is the discovery that decided almost everything else [tested]. By default OpenCode v2's TUI
connects to a **background service shared per user**, with the environment of whoever started it first.
The plugins and local MCP servers run *there*, so they **don't see** the tab's `CLI_COMPANION_*`
variables (only the shell tool sees them). With `--standalone` the TUI starts a private server (`opencode
serve --stdio`) as its own child, which inherits the terminal's environment: the plugin, the MCP
children, and the `{env:NAME}` substitution see it.

Consequences:

- Every generated command (interactive, worker, preset, resume) uses `--standalone`. With the chat
  (section 16) the line of an interactive tab becomes `--server <url> --session <id>` only at the last
  moment: in the saved commands `--standalone` remains.
- The plugin is **inert** unless `CLI_COMPANION_SESSION` is set and `argv` doesn't contain `--service`:
  in the same shared service it does nothing, and outside a cli-companion tab neither.
- A hand-typed `opencode` in a tab works but **without notifications or MCP** [documented limit]. Resume
  always adds `--standalone`.

### 1. Package

**Chosen path: our own folder, discovered on its own** [tested]. The package is
`<config>/plugins/cli-companion-notify/`, where `<config>` is the folder `opencode debug paths` reports
(the `config` line; `%USERPROFILE%\.config\opencode` on Windows, `XDG_CONFIG_HOME` respected). OpenCode
loads plugin-folders with an `index.ts` on its own. Generated files (pure, `version`/`files`):

```text
index.ts                       (first line: fixed header with the version)
skills/<preset id>/SKILL.md
```

The plugin, at runtime, registers **the MCP server `cli-companion`** (`ctx.mcp.transform`, command
`<exe> --mcp`) and **the preset skills** (`ctx.skill.transform`): so no user configuration file is
modified, there's no merge into `opencode.json`, and no environment variable is needed for the package.
Tested: OpenCode loads the *generated* plugin with the real `cli-companion.exe --mcp`, calls `get_task`
against the running app, and gets the task title.

Details of `install`/`uninstall`/`is_installed` (`package.rs`):

- **Recognition**: the first line of `index.ts` is a fixed header (`// cli-companion-notify <version>:
  generated by cli-companion, ...`). A folder with the same name without that header is **foreign** and
  installation refuses it; removal deletes only our folder.
- **Copy and destination**: the files are also written in `plugin_root` (`<app data>/agent-plugins/
  opencode/<target>/`), together with `destination.txt` with the folder where the plugin was placed;
  `uninstall` uses that registered one (and if missing, rereads it from `debug paths`). The destination
  folder is remade from scratch at every installation, no leftovers.
- **`version`**: `<release>-h<hash>` with `fnv32` over index and skills, so it changes when the plugin or
  a preset's text changes.

Alternatives tested and discarded:

- `OPENCODE_CONFIG_DIR`, `OPENCODE_CONFIG`, and `OPENCODE_CONFIG_CONTENT` exist and are respected
  (observed precedence: global < `OPENCODE_CONFIG` / `CONFIG_DIR` < project < `CONFIG_CONTENT`).
  `CONFIG_DIR` wasn't chosen for the package: it would be needed in every terminal and would replace a
  possible user value. The other two are used by automation (below).
- There's no `--config` flag.
- A **single-file** plugin in the `plugins` array is silently skipped: only folders count. That's the
  reason for the folder with `index.ts`.

### 2. Hook events

The plugin subscribes to `ctx.event.subscribe` (the `types` filter is **not** applied in 2.0.30: the
plugin filters itself; the session id is in `data.sessionID`) and for each event runs `<exe> --notify
<event> opencode` with our **own** JSON stdin (keys `session_id`, `source`, `continuing`, `wait`,
`message`, `tool`, `summary`, `reason`): `normalize` is a simple, tested reader, without depending on
someone else's format. Tested outcomes [tested unless indicated]:

| cli-companion event | OpenCode event | Notes |
| --- | --- | --- |
| `session-start` | `session.created` | Starts at the first prompt, not at TUI open. `source` `startup` the first time, `clear` afterwards. If instead an event of a never-seen session appears (`--session`, `--continue`: no `session.created`), `session-start` is sent with `source` `resume`. |
| `finished` | `session.execution.succeeded` | `session.idle` and `session.status` exist in the types but never fire. |
| `needs-input` | `permission.asked` (`wait` permission, `tool` = action, `summary` = resources), `form.created` with `metadata.kind` question (`wait` question), `session.execution.failed` (`wait` other, the error message, e.g. the quota ran out) | `permission.asked` also sends `permission-request`. |
| `session-end` | `session.deleted` | **This only** [limit]: closing the TUI emits nothing (the private server is terminated without running exit handlers: `exit`, `beforeExit`, signals, stdin close were tried). A worker whose OpenCode was closed stays `running` until the tab is closed. |

Sub-agents' sessions (with `parentID`) are ignored.

**End-of-turn block** [tested]. `stop_block_output` writes `{"continue":"<reason>"}` to stdout; the
plugin reads it from the output of `--notify finished` and calls `ctx.session.prompt({ sessionID, text
})`: a second turn starts and the next `finished` carries `continuing: true`, which the core translates
to `already_continuing`. `transcript_path` stays `None` (sessions live in SQLite).

### 3. Session resume

`opencode --session <id>` resumes (ids start with `ses`; a non-existent id creates a new one),
`--continue` the last one [tested].

```rust
ResumeSpec {
    command_names: ["opencode", "opencode.exe", "opencode.cmd"],
    strip_flags: [ --standalone, --session/-s (with value), --continue/-c, --fork ],
    resume_template: "{command} --standalone --session {id}",
}
```

`--standalone` is also removed so as not to duplicate it: the template puts it back always.

### 4. Worker automation

**`opencode run` isn't suitable** [tested]: it exits at the first end of turn (so it can't be blocked and
made to continue) and hangs if stdin is an open pipe. Workers use the **TUI**: `opencode --standalone
--prompt "<bootstrap>"` (`--prompt` sends on its own), plus `--auto` for `Bypass`. The TUI **has no**
`--model` nor `--agent`, so the rest passes through `AutomationLaunch`'s `env` (the contract's first real
application):

| Variable | Contents |
| --- | --- |
| `OPENCODE_CONFIG_CONTENT` | Compact JSON: `model` (if given), `default_agent` (`plan` or `build`), and the mode permission rules |
| `OPENCODE_CONFIG` | Only if the workspace has rules: the file prepared by `WorkerPermissions::prepare` (path in the target's format) |

Level mapping (`mode_rules.rs`):

| `PermissionMode` | Agent | Top-level rules |
| --- | --- | --- |
| `Plan` | `plan` | everything `ask`; `read`/`glob`/`grep`/`skill`/`question`/`execute` and `cli-companion_*` `allow`; the files `*.env` and `*.env.*` `ask` (the `*.env.example` `allow`) |
| `Default` | `build` | the same rules as `Plan` |
| `AcceptEdits` | `build` | those of `Default` plus `edit` `allow` |
| `Bypass` | `build` | only `execute` and `cli-companion_*` `allow`, with `--auto` |

The workspace rules live in the `OPENCODE_CONFIG` file under `agents.build.permissions` and
`agents.plan.permissions`: they come *after* all the top-level rules and the last matching one wins, so
**the workspace rules beat the mode ones**. With `--auto` the explicit `deny` still apply [tested: `git
log` denied, `git status` allowed, `echo` asked].

**MCP server without prompts** [tested]. The model doesn't call the tool directly: with OpenCode's
default "Code Mode" it uses the `execute` tool and writes `tools["cli-companion"].get_task()`. The
permission action is `cli-companion_<tool>`; the `cli-companion_*` `allow` rule (plus `execute` `allow`)
makes it usable without prompts. The bootstrap prompt, "Call the get_task tool", works **unchanged**
(tested with several free models); every MCP call carries `_meta["ai.opencode/sessionID"]`.

**Model**: `provider/model`. The command refuses (`None`) a model `ModelCatalog::is_valid` doesn't
accept; the valid model goes in the JSON, never in the line.

### 5. Worker permissions

User syntax: `action(resource)` or just `action` (= any resource), example `shell(git status *)`
(`RuleFormat::example`); `*` and `?` as wildcards, the last matching rule wins. `validate_rules` trims,
discards empty lines and duplicates, checks shape, length, and control characters. `prepare` writes
`<app data>/worker-permissions/opencode/<ws>.json` (only if it changes) with the `allow` rules and then
`deny` under `agents.build/plan.permissions`, and returns the path for `OPENCODE_CONFIG`; a path not
safe for the shell is an error. The `guide` explains that in bypass the `deny` stay valid.

### 6. Presets

The **plugin** registers the preset skills (custom commands aren't needed). A skill **isn't a slash
command**: it's loaded with the `skill` tool, so the first prompt is `opencode --standalone --prompt
"Use the skill tool to load the skill <id>, then follow its instructions."` [tested in the TUI].
`skill_path` is `skills/<id>/SKILL.md` and the content is `preset.skill_text()` identical (conformance
verifies it). A custom command file would have worked (`--prompt "/cmd"` expands in the TUI, not in
`run`) but isn't needed.

### 7. User skills

Declared: `windows_dir()` → `<config>/skills` (`XDG_CONFIG_HOME/opencode/skills` or
`~/.config/opencode/skills`), `wsl_home_subpath()` → `.config/opencode/skills`. OpenCode also reads
`~/.claude/skills`; for the same id `~/.config/opencode/skills` wins [tested with a fake home]: enabling
both integrations produces no duplicates.

### 8. Usage limits, 9. Usage, 10. Input profile

Not declared (`None`):

- `usage_limits`: OpenCode uses provider keys and subscriptions, no window.
- `session_usage`: sessions live in the SQLite database `opencode.db`, there's no transcript on file,
  and the contract takes a path (see "Points where the core should grow").
- `input_profile`: image paste hasn't been verified, the terminal's standard behaviour applies.

### 11. Models

Shape `provider/model` (also `provider/a/b`, `:tag`, e.g. `ollama/llama3:8b`). Recommended (`models.rs`):
`opencode/gpt-5.4-mini` (Standard), `opencode/gpt-5.5` (Strong), and `opencode/big-pickle` (Standard),
all from OpenCode Zen; `default_model` `None` (the user's configuration applies). `is_valid` =
`valid_model_shape` plus a valid provider (lowercase, digits, `.`, `_`, `-`) and non-empty segments after
the first `/`: a name without a provider is refused. It's the second level described in section 11 of
the contracts.

### 12-13. Effort and Bot interactive launch

Effort isn't declared (no flag in the TUI). The Bot interactive launch (`interactive_launch.rs`) reuses
the already-tested parts: the model goes in `OPENCODE_CONFIG_CONTENT` with only the `model` field (same
variable as workers, without permissions or starting agent), the skill is the first prompt
(`plugin_skills::skill_command`, shared), and restore is `opencode --standalone`. The system instructions
file is the `instructions` key of the same JSON (`mode_rules::interactive_content`).

### 16. Chat: `ChatBridge`

OpenCode's chat uses the **shared server** architecture (analysis: `docs/analisi/chat-unificata.md`,
sections 2 and 4.3): the app starts a private `opencode serve` per tab, and the TUI in the terminal and
the chat are **two clients of the same server**, hence of the same session. A message written from one
side appears in the other, and a permission is answered from both. Code: `agents/opencode/chat/`.

**Lifecycle** (steps 1-4 of the launch with a support process, contract 16 above):

1. *Terminal open* (`prepare_launch`, `launch.rs`/`server.rs`). A free port on `127.0.0.1` is chosen, a
   random password (256 bits) is generated, and `opencode serve --hostname 127.0.0.1 --port <port>` is
   started as a child of the app, in the workspace folder and with the **terminal's environment**
   (`CLI_COMPANION_SESSION`, `_TOKEN`, `_PORT`, and a Bot's `OPENCODE_CONFIG_CONTENT` included): the
   plugin and notifications work as with `--standalone`. The password goes **only** in the process's
   environment and in the tab shell's `OPENCODE_SERVER_PASSWORD`: never in `argv`, logs, or the frontend
   (the frontend uses Tauri commands, it doesn't speak HTTP to the server). It doesn't wait for it to be
   ready. Windows and native Linux only: in WSL nothing starts, the terminal starts with `--standalone`,
   and the chat reports "not yet available in WSL" (separate task).
2. *Launch line* (`launch_command`, `command.rs`). The version is checked (only 2.x, `version.rs`,
   outcome in memory for a minute), the server is awaited (`GET /api/info`, up to 25 s), the session is
   chosen (that of `--session <id>` if it's a resume, otherwise a new one with `POST /api/session`), and
   `opencode --standalone [...]` becomes `opencode --server http://127.0.0.1:<port> --session <id> [...]`.
   `--standalone`, `--continue`, and `--fork` are removed; the rest (e.g. `--prompt "..."` of a Bot with
   a skill) stays as it is. A line that already indicates `--server` or that doesn't launch `opencode`
   isn't touched. If something fails the line stays the original one: the tab opens without chat.
3. *Chat* (`open`, `session.rs`). A thread subscribes to `GET /api/event` (SSE), then reads the history
   from `GET /api/session/<id>/message`: what arrives in between stays in the stream and is applied
   afterwards. If the stream drops it reconnects (0.5 s, doubling up to 5 s), rereads the history, and
   sends a `Snapshot`; if the server process ended it sends `Closed` with the reason. Closing the chat
   stops the thread but **not** the server: that's the terminal's.
4. *Terminal end* (`release_launch`). The server stops with its whole tree (`taskkill /T /F` on Windows,
   the process group on Linux); on app exit they all stop.

**Commands.** Message: `POST /api/session/<id>/prompt` (appears immediately in the chat with a
provisional id, which the server event replaces; if the server refuses, it disappears). Interrupt: `POST
.../interrupt`. Permission: `POST .../permission/<request>/reply` with `{"decision":"once|always|reject"}`
[tested]: the card has the three replies, and closes on `permission.replied` even if the reply came from
the TUI. Question: see below. `features()` says `permission_reply`, `question_reply`, and `interrupt`. Attachments arrive as paths in the text
(`send_message`'s base behaviour).

**Mapping** (`mapping.rs`, live events; `history.rs`, history). `session.text.*` and
`session.reasoning.*` → `Assistant`/`Reasoning` streaming (`AppendText`, closed by `.ended` or by the
start of a tool); `session.tool.called/progress/success/failed` → `Tool` with input, output, and diff
(if the server doesn't send a diff, for `write` and `edit` the adapter computes it from the arguments,
`diff.rs`); `permission.asked/replied` → `Permission` (id `permission:<server id>`, never
`permission:hook:`); `session.usage.updated` → `TurnEnd` usage; `session.execution.started/succeeded/
failed/interrupted` → end of turn (closes streaming text, in-progress tools, open permissions and
questions); `session.retry.scheduled`, `session.compaction.started` → `Notice`; `form.created` →
`Question`, closed by `form.replied`/`form.cancelled`; `session.inbox.enqueued` → `User` (`Chat` if it matches a message
written from the chat, otherwise `Terminal`). **Unknown events are ignored**, as are fields: all the
knowledge of the names is in `wire.rs` (multiple names per field, never an error). The exception is an unknown
`*.asked` event: it's a request, so it becomes a notice and a terminal question.

**Questions** (`forms.rs`, `mapping/requests.rs`). OpenCode asks with a *form*: a title and one or more fields
(`Form.Info` in the server's OpenAPI). The chat shows them all and answers with `POST
/api/session/<id>/form/<form>/reply` and `{"answer":{"<key>": <value>}}`; Decline and Cancel are both `DELETE
/api/session/<id>/form/<form>`, the only refusal the server has. The forms opened before the chat connected
come from `GET /api/session/<id>/form`, read again at every reconnection.

| Field | From the chat | Terminal pane |
| --- | --- | --- |
| `string` | text with length limits and the `email`, `uri`, `date` formats; a choice with `options`, plus free text with `custom` | `pattern`, `date-time`, text limits together with `options` |
| `number`, `integer` | with whole limits | limits with decimals or infinite |
| `boolean` | Yes / No | |
| `multiselect` | the options, plus free text with `custom` | `minItems` above 1, `maxItems` below the number of options |
| `external` (an address to open) | | always |
| any type with `hidden` or a `when` condition, an unknown type or property | | always |

One field for the terminal sends the **whole form** there. The server's outcomes: 2xx closes the card as
answered; 409 or `FormNotFoundError` means someone else closed it; 400 keeps the card open with the error; a
404 without the server's error name, or a 405, means the route doesn't exist, and from then on the questions
go to the terminal pane. If `GET .../form` already says so, no card is offered at all. The placeholder of a field
and several default options of a `multiselect` aren't shown.

**Losses and limits.**

- The API is "Experimental" (v0.0.1) and the **event and response field names are inferred** from
  experiment 7.1 and the plugin, not registered: the test fixtures (`chat/tests/fixtures/*.sse`) are
  hand-written on those events. To replace them with real streams, launch the app with
  `CLI_COMPANION_OPENCODE_SSE_LOG=<file>` and use the chat: every server event is appended to the file
  (one JSON line; it contains the conversation's content, local trials only, and only in debug builds).
- The `prompt` body has three tried forms in order (`{"text"}`, `{"prompt":{"text"}}`, `{"parts":[...]}`):
  it moves to the next only if the server answers 400/422, and the one that works is remembered
  (`api.rs`).
- A session requested with `--session` isn't verified: if the server doesn't know it, the TUI creates
  it, as always, and the chat stays on the old one.
- A hand-typed `opencode` in the terminal, a custom launch, and workers (task T5) remain without chat.
- The server's experimental functions (voice, artifacts) remain out.
- An app that exits badly (crash) leaves its tabs' servers alive: they listen only on `127.0.0.1` and
  with their password.
- The plugin still sends `permission-request` to the app; the core doesn't hold it as a card (OpenCode's
  hook can't receive a decision, see contract 16), so in Chat view there's a single card, the server's.

### Summary: what OpenCode declares

| Contract | Outcome | Why |
| --- | --- | --- |
| `package` | Yes | our plugin folder; MCP and skills registered at runtime; only 2.x |
| `hook_events` | Yes | stdin decided by our plugin; end-of-turn block tested |
| `session_resume` | Yes | `--session`/`--continue` tested, always with `--standalone` |
| `automation` | Yes | TUI with `--prompt` and `env` (`OPENCODE_CONFIG_CONTENT`/`OPENCODE_CONFIG`); `run` not suitable |
| `worker_permissions` | Yes | `action(resource)`, file in `OPENCODE_CONFIG` that beats the mode rules |
| `plugin_skills` | Yes | plugin skills loaded from the first prompt |
| `user_skills` | Yes | `<config>/skills`; no duplicates with `~/.claude/skills` |
| `usage_limits` | No | no usage window |
| `session_usage` | No | no transcript on file |
| `input_profile` | No | image paste not verified |
| `models` | Yes | `provider/model`, own rule inside the generic shape |
| `effort` | No | no effort flag in the TUI nor in the launch (only `run --model provider/model#variant`, not verified in `OPENCODE_CONFIG_CONTENT`) |
| `interactive_launch` | Yes | model in `OPENCODE_CONFIG_CONTENT` (the TUI has no `--model`), skill from the first prompt, effort ignored (not declared) |
| `chat_bridge` | Yes | private server per tab (`opencode serve`) with TUI `--server` and chat as an equal client; Windows and native Linux only |
| `startup_dialogs` | No | no dialog before the session to recognise; the terminal pane covers it |
| `assistant` | Yes | `opencode acp` with a configuration folder of ours; the user's model and providers |

What the user sees: enabled from Settings → General → Integrations and with the package installed
(**Install**) for a detected 2.x, an "OpenCode" card, the `builtin:opencode` launch, OpenCode as an agent
fixable in Bots (also with plugin skills), OpenCode as **Agent** of workers and tasks with the suggested
models and the rules in the worker settings. Without a package or with a version other than 2 the tasks
using it stay queued with "Waiting".

### What was verified and what wasn't

Done by hand on this PC (OpenCode v2.0.30, Windows):

- version detection and `opencode debug paths`;
- a real install / `is_installed` / remove cycle in a fake home (ignored test
  `opencode_real_install_cycle_in_a_fake_home`, runnable with `cargo test -- --ignored`);
- OpenCode loading the **generated** plugin with the real `cli-companion.exe --mcp`, calling `get_task`
  against the running app, and receiving the task title;
- the plugin prototype in the TUI: `session-start`, `finished`, block and continuation,
  `permission-request`/`needs-input`, loading a skill from `--prompt`;
- the permission precedence rules, `--auto` with `deny`, the fake skills home.

**Not done through the app's interface** (the dev build can't run alongside the installed app: same
data folder). Manual checklist left:

- [ ] Integrations page: OpenCode "Found" and then "Ready" after **Install**;
- [ ] `builtin:opencode` tab: starts, at turn end sound and ✓, permission request ❗;
- [ ] a Bot with a plugin skill (with OpenCode as a fixed agent and as the workspace agent);
- [ ] a complete worker up to `complete_task`, with workspace model and rules;
- [ ] tab resume after app restart;
- [ ] WSL with a native OpenCode in the distro;
- [ ] chat (section 16), with a free `opencode/*` model: the Terminal | Chat selector appears; a new tab
      and one resumed after restart show the same session in the TUI and the chat; a message written from
      one side appears in the other; text and reasoning stream; a tool shows input, output, and diff; a
      permission card (Allow once / always / Deny) unblocks the agent and closes even if answered from
      the TUI; a question with several fields is completed from the chat, closes when it's answered in the TUI,
      and is still there if the chat is opened after it was asked; Interrupt stops the turn; closing the tab makes the `opencode serve` process disappear
      (Task Manager); with `CLI_COMPANION_OPENCODE_SSE_LOG` the real events are logged to replace the
      fixtures.

The questions (`form`) are written from the server's OpenAPI (`https://opencode.ai/v2/openapi.json`, read in
December 2026) and tested only with the fake server: OpenCode wasn't installed on the PC.

### Sources

OpenCode v2 documentation (consulted on 2026-11-04):
[Home](https://opencode.ai/v2/docs/) ·
[Config](https://opencode.ai/v2/docs/config/) ·
[Plugins](https://opencode.ai/v2/docs/plugins/) ·
[Writing plugins](https://opencode.ai/v2/docs/build/plugins/) ·
[Server](https://opencode.ai/v2/docs/build/server/) ·
[MCP servers](https://opencode.ai/v2/docs/mcp-servers/) ·
[Permissions](https://opencode.ai/v2/docs/permissions/) ·
[Skills](https://opencode.ai/v2/docs/skills/) ·
[Commands](https://opencode.ai/v2/docs/commands/) ·
[CLI](https://opencode.ai/v2/docs/cli/).
Where the documentation and the behaviour differed, the test on 2.0.30 won (for example the `types`
filter of events, `session.idle`).

### Points where the core grew, and those that remain

Emerged from the integration (the core isn't worked around with an `if`, a contract is extended).
**Done**, with Claude Code still passing:

1. **`provider/model` models**: the *name*'s validation is delegated to the integration
   (`ModelCatalog::is_valid`, used by `automation_command`, `resolve_spec_agent`, and the worker
   settings); a first generic barrier on the shape remains, `valid_model_shape` (admits `/` and `:`), in
   spec parsing (`board/spec.rs`), in the MCP tools' `pattern` (`MODEL_SHAPE_PATTERN`), and in the
   frontend.
2. **Environment variables for a launch**: `AutomationLaunch { command, env }`, with validators in the
   contract, per-tab preparation in the backend (`pty/staged_env.rs`, `pty/env.rs`), and forwarding on
   WSL with `WSLENV` and `/u`.

**Remaining**:

3. **Usage without a transcript on file**: `SessionUsageReader` presupposes a file (`transcript_path`);
   OpenCode has sessions in SQLite.
4. **Session end without an exit event**: the core knows `session-end` only if the agent sends it; an
   agent that dies silently leaves the worker `running` until the tab closes.

Each is a core change covered by conformance tests and by the `FakeIntegration`, and must be done with
the existing integrations still passing.

## Reference integration n. 3: Pi

Pi (pi coding agent, npm package `@earendil-works/pi-coding-agent`) is the third integration, in
`agents/pi_agent/`. The id is `pi-agent` and not `pi`: the architectural test looks for each agent's name
as a substring in the core, and `pi` appears in `api`, `pipe`, `spinner`… Conformance passes without any
`if` in the core. The only change is in the conformance suite: the permissions file is checked only for
those declaring `worker_permissions`.

### Versions: only 1.x

`pi --version` prints `1.6.0`. `version.rs` accepts only major 1; with another version installation is
refused with a message naming it.

### Core

- **Agent folder**: `PI_CODING_AGENT_DIR` (with `~` expanded) or `~/.pi/agent`. On WSL it's read with
  `bash -lc` in the distro and translated with `wsl_to_windows_path` (`agent_dir.rs`).
- **Extension**: `extension.ts` is a TypeScript module Pi loads on its own from
  `<agent>/extensions/<name>/index.ts`. `extension.rs` generates it by substituting the placeholders
  `__NOTIFY_COMMAND__`, `__AGENT_ID__`, `__MCP_SERVER__`, and `__MCP_COMMAND__`. Without
  `CLI_COMPANION_SESSION` it's inert, so a `pi` launched outside cli-companion doesn't change.

### 1. Package

Destination `<agent>/extensions/cli-companion-notify/`, with `index.ts` and `skills/<preset>/SKILL.md`.
No Pi configuration file (`settings.json`, `models.json`) is touched.
- The header line of `index.ts` acts as a marker: a folder with the same name but without the marker
  belongs to someone else and installation refuses it.
- In `plugin_root` remain a copy of the package and `destination.txt` with the destination, which
  uninstallation uses.
- `version` is the fnv32 of the generated files, so a package change shows up as an update.

The extension registers the MCP server with `pi.registerMcpServer` (`exposure: "direct"`) and the preset
skills with the `resources_discover` event.

### 2. Hook events

| Pi event | Core event |
| --- | --- |
| `session_start` | `session-start` |
| `agent_before_settle`, `outcome: "completed"` | `finished` |
| `agent_before_settle`, other outcome | `needs-input` (other) |
| `ui_prompt_start` | `needs-input` (question, with the title) |
| `session_shutdown` | `session-end` |

`hook_events.rs` normalises `source`/`reason`:
- `new` becomes `clear`;
- `resume`, `fork`, and `reload` become `resume`;
- the other values (`startup`, `quit`…) pass unchanged.

The end-of-turn block (`stop_block_output`) is `{"continue":"<reason>"}`. The extension delivers it with
`pi.sendUserMessage(reason, {deliverAs: "followUp"})` and answers `{continue: true}` to
`agent_before_settle`.

Notification process limits, the same as OpenCode:
- 10 s timeout;
- stdout read up to 64 KB;
- prompt truncated to 2000 characters;
- events without a session id ignored.

### 3. Session resume

The command is `{command} --session {id}`, with `command_names` `pi`, `pi.exe`, and `pi.cmd`. From the
original command, `-c`/`--continue`, `-r`/`--resume`, `--session`, `--session-id`, `--fork`, and
`--no-session` are removed.

### 4. Worker automation

```
pi [--model <provider/model>] [--thinking <level>] [--tools read,grep,find,ls] "<bootstrap>"
```

`--tools` appears only in Plan. It's an allowlist of the built-in tools: it leaves the MCP ones, so the
worker can still talk to cli-companion. No environment variables are needed (`env` empty).

### 5. Worker permissions

Not declared: Pi has no permission system nor a flag to disable prompts. In Plan the only limit is
`--tools`; in the other modes the workers work without limits. The README says so to the user.

### 6-7. Presets and user skills

The preset skills arrive from the package and a preset is invoked with the prompt `/skill:<name>`. The
user's skills live in `<agent>/skills`.

### 8. Usage limits, 9. Usage, 10. Input profile

- **Usage limits**: not declared. Pi talks with different providers and none exposes a common plan.
- **Usage**: from the JSONL v3 transcript (`.../sessions/<folder>/<file>.jsonl`). The `usage` of the
  `assistant` messages are summed, counted once per entry id; context and model come from the last
  `assistant` message. Reading is incremental, with an offset cache limited to 512 files.
- **Input profile**: not declared.

### 11. Models

No catalogue and no recommendation: Pi uses the user's configured providers. The name is
`provider/model` and `is_valid` requires:
- `valid_model_shape`;
- no `:` (in Pi the `:level` suffix is thinking, which here is the effort);
- at most 64 characters.

### 12-13. Effort and Bot interactive launch

Effort Low…Max becomes `--thinking low…max`. A Bot's launch is:

```
pi [--model m] [--thinking x] [--append-system-prompt "<instructions file>"] ["/skill:<name>"]
```

The restore command is the same without the skill.

### 14. Headroom proxy: `ProxyRouting`

Pi doesn't read `ANTHROPIC_BASE_URL` nor `OPENAI_BASE_URL`: the endpoint is the provider's `baseUrl`
(from `models.json` or from an extension), and the app never modifies the user's files. The contract
(`proxy_routing.rs`) therefore returns two variables read by the `cli-companion-notify` extension:
`COMPANION_PROXY_URL` (the proxy's base URL) and `COMPANION_PROXY_OPENAI_UPSTREAM` (the effective OpenAI
upstream). The names don't have the `CLI_COMPANION_` prefix, reserved to the core.

At `session_start` the extension (always inert without `CLI_COMPANION_SESSION`) iterates over
`ctx.modelRegistry.getAll()`, which also includes the providers of `models.json`, and redirects with
`pi.registerProvider(name, { baseUrl })` (only `baseUrl`: models, authentication, and API stay) the
providers:

- with API `anthropic-messages` and `baseUrl` `https://api.anthropic.com` → the proxy's URL;
- with API `openai-completions` or `openai-responses` and `baseUrl` equal to the upstream (compared
  case-insensitively, without trailing `/` and `/v1`) → the proxy's URL plus `/v1`.

Every error is ignored: the session never breaks because of the proxy. Verified with a Headroom proxy
with `--openai-api-url https://api.deepseek.com` and a `deepseek` provider (`openai-completions`) in
`models.json`: `POST /v1/chat/completions` arriving at the proxy, forwarded to
`https://api.deepseek.com/v1/chat/completions`.

### 15. Chat: `ChatBridge`

Pi's chat is the **mirror from the extension** (analysis: `docs/analisi/chat-unificata.md`, sections 2
and 4.3): the extension runs inside the TUI's process, receives the same events as the RPC mode, and
sends them to the chat; Pi doesn't let a second client connect to an already-started TUI, and the RPC
mode is a process without a TUI. The launch doesn't change and the notifications (section 2) stay as
before. Code: `agents/pi_agent/chat/`; extension: `extension.ts` (`chatMirror`).

```text
extension (in the TUI) --stdin/stdout JSONL--> cli-companion --chat-bridge pi-agent
bridge --frame `hello` {port, key} via IPC (like --notify chat, with the tab's secret, every second if nobody is connected)--> app
app (PiChat) --TCP 127.0.0.1:<bridge port>, first line {"key":..}--> bridge
```

1. **Extension.** `chatMirror` starts at `session_start` only if `ctx.mode === "tui"` (and only with
   `CLI_COMPANION_SESSION`, like everything else: outside a tab it's inert). It launches **once** the
   child `<exe> --chat-bridge pi-agent` with stdin/stdout piped (`stdio: ["pipe","pipe","ignore"]`; no
   socket from Node) and stops it at `session_shutdown`. The child doesn't keep Pi alive; if it exits on
   its own it's relaunched at most 3 times (after 1, 5, and 30 s). Pi reloads the extension at every
   session replacement (`/new`, `/resume`, `/fork`, `/reload`): the old bridge dies with
   `session_shutdown`, the new one announces itself, and the chat reconnects.
2. **Bridge** (`relay.rs`, `protocol.rs`). It opens an ephemeral port on `127.0.0.1` with a random
   256-bit key and announces it to the app (`hello`) until someone is connected; it accepts one
   connection at a time (the new one replaces the old, at most 4 together) and only from whoever
   presents the key, which travels only on the channel authenticated with the tab's secret. Once
   connected, the app tells the extension `attach` (sends the history and then the events); on close it
   says `detach` and resumes the announcements. The events pass **as they are** on the socket (IPC is
   for small frames); the app's commands (`send`, `abort`) the bridge rebuilds from scratch before
   writing them to stdout: only what the bridge built reaches the extension. It exits when stdin closes.
   Limits: 1 MiB per event, 64 KiB per command, 32 KiB per message; a line that's too long is discarded.
   Lines are separated **only on LF** (U+2028 and U+2029 sit inside JSON strings): no `readline`.
3. **Frames** (extension → app, `t`): `hist_begin`/`hist`/`hist_end` (the history from
   `sessionManager.getBranch()`, last 400 entries, at every `attach`, with `busy`), `msg_start`/`msg_end`
   (messages reduced per role: `user`, `assistant` with `text`/`thinking`/`tool` blocks, `toolResult`,
   `bashExecution`, `custom`, `summary`), `delta` (text or reasoning, grouped per 40 ms),
   `tool_start`/`tool_update`/`tool_end` (partial results at most every 250 ms; calls made by another
   tool, with `parentToolCallId`, are ignored), `settled` (from `agent_settled`), `compaction` (from
   `session_compact` and `session_compact_failed`), `prompt`/`prompt_end` (from `ui_prompt_*`; a dialog
   still open is sent again with the history), and
   `error`. Every text has a cap (32 KiB, output 32 KiB, arguments 64 KiB, diff 96 KiB) and a line over
   1 MB (in bytes) isn't sent.
4. **Mapping** (`mapping.rs`, pure). The ids come from Pi, so history and live talk about the same
   elements: `user:<ts>`, `text:<ts>:<index>`, `think:<ts>:<index>`, `tool:<call id>`, `bash:<ts>` (the
   user's `!` command); notices, questions, and end of turn have a counter. The diff comes from `edit`'s
   arguments (`oldText`/`newText`) and `write`'s (`content`), then, once the tool is finished, from the
   unified diff `edit` puts in `details.patch`. `agent_settled` closes the tools left open (`Interrupted`
   / `Not executed`) and produces the `TurnEnd` (Interrupted if `aborted`, Failed if the last response
   was an error); the turn messages' `usage` is summed there. A user message's origin is `chat` or
   `automation` if the extension sent it (it remembers the last 16), otherwise `terminal`.
5. **Commands.** Send: `pi.sendUserMessage(text, { expandPromptTemplates: true })`, with
   `deliverAs: "steer"` if Pi is working (`ctx.isIdle()` false). Interrupt: `ctx.abort()`. Attachments
   arrive as paths at the end of the text (the contract's base behaviour: Pi reads files and images with
   `read`).
6. **Session** (`session.rs`). It waits for the `hello` (from `on_frame`), connects outside the hub's
   thread, and translates the events; the resent history replaces the list (`Snapshot`). If the bridge
   disappears the chat says so and reconnects at the next `hello`; if after 5 s it has never connected it
   warns that the active extension is needed (Pi already open before the app update: it must be
   restarted).
7. **Questions.** Pi tells the extensions that a dialog (`ctx.ui.*`) opened and closed, but gives them no way to
   answer the dialog of another one: `question_reply` is `false`. The chat doesn't simulate keys.

   | Request | From the chat | Terminal pane |
   | --- | --- | --- |
   | dialog of an extension (`select`, `confirm`, `input`, `editor`...) | its title, in a card | the answer; the pane opens by itself |
   | permissions | Pi has none | |

   The card goes away when the dialog ends, however it ends, and when the link with Pi drops; if the dialog
   is still open it comes back with the next history.
8. **What's lost.** The model's new automatic retries (`auto_retry_*`) aren't extension events,
   so the model's error is seen as a notice and then the response; no permissions (Pi has none) nor
   todo; model, reasoning, and mode aren't changed from the chat (`live_controls` base). The session of a
   `pi` launched by hand outside a tab, or in RPC/JSON/print mode, has no chat.

### Summary: what Pi declares

| Contract | Pi |
| --- | --- |
| Package | extension in `<agent>/extensions/cli-companion-notify/` |
| Events | yes, from the extension |
| Resume | `--session {id}` |
| Automation | yes; Plan with `--tools` |
| Worker permissions | no |
| Presets | yes, `/skill:<name>` |
| User skills | `<agent>/skills` |
| Usage limits | no |
| Usage | yes, from the JSONL |
| Input profile | no |
| Models | `provider/model`, no recommendation |
| Effort | `--thinking` |
| Interactive launch | yes, with `--append-system-prompt` |
| Headroom proxy | yes, through the extension (`COMPANION_PROXY_URL`, `COMPANION_PROXY_OPENAI_UPSTREAM`) |
| Chat | yes, mirror from the extension through the `--chat-bridge` bridge process |
| Startup dialogs | no, the terminal pane covers them |
| Assistant | yes, `pi --mode rpc` with only our extension |

### What was verified and what wasn't

Verified with Pi 1.6.0 on Windows: an extension prototype loaded from `extensions/`, the received events,
`registerMcpServer`, the flags `--tools`, `--thinking`, `--model`, `--append-system-prompt`, and
`--session`, and the JSONL format of the sessions.

To verify: the package installed by the app, end to end (installation, notifications, worker, usage) and
the WSL environment.

The chat (section 15) is written from the Pi 1.6 documentation (`docs/extensions.md`, `docs/json.md`,
`docs/session-format.md`): the mapping tests' fixtures are built by hand on those formats and no model
was called. To try in the app, with a low-cost model: text and reasoning streaming, an `edit` tool and a
`write` one (diff), a dialog of an extension (the pane opens and closes), sending from the chat while Pi works
(steer), interrupt, `/new` and `/resume` with the
chat open, Pi in WSL.

## Reference integration n. 4: Codex

Codex CLI has its package (`cli-companion` profile with MCP and hooks, skills), its worker launch
(`codex --no-daemon --profile cli-companion ...`), the account limits (`app-server --stdio`), and the
models (Codex's cache, or `model/list` of a tab's server). This section describes the contract that uses
them all together in the richest way: the **chat** (task T-Codex, analysis: `docs/analisi/codex-chat.md`).
Code: `agents/codex/chat/`.

### Versions: from 0.178 onward

`codex app-server` declares itself `[experimental]` and its protocol can change between versions. The
chat opens with any `0.x` from `0.178` onward (`version.rs`: `MAJOR` and `MIN_MINOR`); with an earlier
version, another major, or an unreadable version the tab works as always, only with the terminal, and
`open` reports "The chat requires Codex 0.178 or later (found version: ...)". The message format is read
tolerantly: if a newer version really changes the protocol, `initialize` and the thread's open/resume
decide, which if they fail leave the tab with only the terminal and the reason. Trying a new minor =
recording the streams (see below), regenerating the schemas (`codex app-server generate-json-schema --out
<folder>`), updating the fixtures; if the protocol breaks, the adapter is adapted (`wire`, `items`,
`mapping`).

### 16. Chat: `ChatBridge`

The **shared server** architecture, like OpenCode: the app starts a private `codex app-server` per tab,
the TUI in the terminal (`codex --remote ws://127.0.0.1:<port>`) and the chat are **two clients of the
same server**, hence of the same session. A message written from one side appears in the other, a
permission is answered from both, and the interrupt from the chat stops the turn in the TUI.

**Lifecycle.**

1. *Terminal open* (`prepare_launch`, `launch.rs`/`server.rs`). A free port on `127.0.0.1` and a random
   token (256 bits). The process starts **on a separate thread** (the hook probe costs a second the first
   time and `prepare_launch` can't wait): `codex app-server --listen ws://127.0.0.1:<port> --ws-auth
   capability-token --ws-token-sha256 <digest> -c ...`, in the workspace folder and with the terminal's
   environment (`CLI_COMPANION_SESSION`, `_TOKEN`, `_PORT`). The token stays **in the app's memory** and
   in the tab shell's `CODEX_CLI_COMPANION_TOKEN` variable: on the server's command line there's only the
   **SHA-256 digest** (`--ws-token-sha256`, tested), from which the token can't be recovered; no token
   file on disk. In WSL nothing starts: the terminal starts with `--no-daemon` and the chat reports "not
   yet available in WSL".
2. *Launch line* (`launch_command`, `command.rs`). The server is awaited (`GET /readyz`, up to 40 s) and
   `codex --no-daemon --profile cli-companion [--model ...] [-c ...] ["prompt"]` becomes `codex --remote
   ws://127.0.0.1:<port> --remote-auth-token-env <VAR> --profile cli-companion [...]`. A **resume**
   (`... resume <id>`) keeps `--profile` in front and puts the server options **after the id** (`codex
   resume <id> --remote ...`, the tested form). A line that already indicates `--remote` or that doesn't
   launch `codex` isn't touched; if something fails the line stays the original one and the tab opens
   without chat.
3. *Chat* (`open`, `session.rs`). A thread connects to the server (`rpc.rs`, `ws.rs`), then finds the
   conversation (see below) and subscribes to it. If the connection drops it reconnects (0.5 s, doubling
   up to 5 s), rereads the history, and re-sends a `Snapshot`; if the server process ended it sends
   `Closed` with the reason. Closing the chat doesn't stop the server: that's the terminal's.
4. *Terminal end* (`release_launch`). The server stops with its tree (`taskkill /T /F`; the process group
   on Linux); on app exit they all stop.

**The profile doesn't reach the server: `-c` and the hooks' trust.** `app-server` doesn't accept
`--profile`, and the TUI in `--remote` mode carries neither the MCP server nor the profile's hooks to the
server (tested). They're given to it with `-c` (`overrides.rs`), identical to the profile's (a test
compares them with `package::profile`): `mcp_servers.cli-companion` and one `hooks.<Event>` for
`SessionStart`, `Stop`, `PermissionRequest`, `SessionEnd`. The hooks given with `-c` stay `untrusted` and
don't start: `hooks.state` is needed with the fingerprint (`currentHash`) that only Codex computes. A
**probe** (`trust.rs`: `codex app-server --stdio` with the same hooks, `hooks/list`) reads it; the
fingerprint depends only on the hook's content, not its origin (tested: equal to that of the same hook in
`config.toml`), so the probe is done once per app path and Codex version and is remembered. On Windows
Codex is launched from `cmd /c` (the npm shims): every `-c` value uses literal TOML strings and contains
at least one space (so Rust always puts it between quotes), and the app's path can't have the characters
`cmd` interprets (`exe_is_safe`; otherwise the server doesn't start and the tab stays without chat). `-c`
is "Deprecated" in the help: it's the declared risk, mitigated by the fallback to the terminal alone.

**Hand-written WebSocket client** (`ws.rs`, `sha1.rs`). In the dependency graph there's no WebSocket
client; `tungstenite` would have brought `sha1`, `rand`, `bytes`, and more into `Cargo.lock` without
being able to verify it, to use a few functions: handshake with `Authorization: Bearer` and
`Sec-WebSocket-Accept` verification (hand-written SHA-1, with the test vectors), text frames, ping/pong,
close, fragments, 64-bit lengths, size limit (32 MiB), no extension. The token never appears in `Debug`,
logs, or errors.

**Session** (`session.rs`, `history.rs`). The thread is created by the TUI. The chat discovers it from
`thread/started` (it also arrives to non-subscribed connections) or, if it opens after the TUI, from
`thread/loaded/list` + `thread/read` (the resume one is chosen, otherwise the most recent; sub-agents and
ephemeral threads are excluded), then subscribes with `thread/resume`. As long as no message has been
written the server has no rollout and answers `no rollout found`: it retries every second. The history
comes from `thread/turns/list` (the last 50 turns, in reverse order; fallback to `thread/read` with the
turns, which the server declares deprecated) and gives a `Snapshot`; pending approval requests are
recapitulated by the server after the resume. `/new`, `/fork`, and `/resume` in the TUI open another
thread: the chat restarts from an empty `Snapshot` and follows it. `initialize` requests `experimentalApi`
(needed by `thread/settings/update`) and disables the notifications the chat doesn't use.

**Commands.** Message: `turn/start` with `clientUserMessageId` (`cli-companion:...`: the server returns it
in `userMessage.clientId`, [tested], so `Chat` is distinguished from `Terminal`); with a turn in progress
`turn/steer`, and if the turn finished meanwhile `turn/start`. It appears immediately with a provisional id
that the server element replaces. Interrupt: `turn/interrupt` (no turn = nothing to do). Permission: the
reply to the server request with the same `id` (`accept` / `acceptForSession` / `decline`); the card's
options come from `availableDecisions` (the persistent rules, `acceptWithExecpolicyAmendment` and
`applyNetworkPolicyAmendment`, are **not** shown) and the card closes on `serverRequest/resolved` even if
the reply came from the TUI.

**Requests to the user** (`approvals.rs`, `grants.rs`, `questions.rs`, `mapping/requests.rs`). The answers follow
the schemas of `codex app-server generate-json-schema --experimental`. Every request keeps its JSON-RPC `id`
until someone answers (`serverRequest/resolved`), the turn changes, or the connection drops; the server sends the
pending ones again after `thread/resume`.

| Request | From the chat | Terminal pane |
| --- | --- | --- |
| `item/commandExecution/requestApproval` | permission card with the command, the folder, the network host and the extra permissions it asks for; the decisions in `availableDecisions` | |
| `item/fileChange/requestApproval` | permission card with the files and the folder it opens for writing | |
| `item/permissions/requestApproval` | permission card with one line per grant (network, each path and its access); Once = this turn, Always = this session; the answer gives back exactly the profile shown | |
| `execCommandApproval`, `applyPatchApproval` (old form) | permission card with the command or the whole diff | |
| `mcpServer/elicitation/request` that asks the consent for a tool | permission card with the tool and its parameters; Always only if the server admits `session` | |
| `item/tool/requestUserInput` | all the questions, with options, free text (`isOther`) and secrets (`isSecret`) | questions without an id or a text, or over the limits of the chat |
| `mcpServer/elicitation/request`, mode `form` | text, number, yes/no, single and multiple choice; accept, decline, cancel | other fields, patterns, limits on how many options; a form with metadata |
| `mcpServer/elicitation/request`, modes `url`, `openai/form`... | | always |
| a request with an unknown name | a notice with its name | always, and never approved |

A permission whose content is missing, has an unknown form, or doesn't fit in the card can only be denied, and
the card says so. Free text goes back as the TUI writes it: `user_note: <text>`, after `None of the above` when
the question has options. The requests meant for the program (`item/tool/call`, `currentTime/read`...) are ignored.

**Live controls with a session open** (`live_controls`: model, reasoning, and mode are all live).
`thread/settings/update` applies the choice immediately to the thread, so also to the next message
written in the TUI; the choice is also remembered for the chat's `turn/start` and, if the thread doesn't
exist yet, applied when it appears. Mode: `Plan` = read-only + `never`, `Default` = read-only +
`on-request`, `AcceptEdits` = workspace-write + `on-request` (on Windows only if
`windowsSandbox/readiness` is `ready`, otherwise an error with the reason), `Bypass` only at launch. The
model list comes from `model/list` of a ready tab's server (`catalog.rs`, with `models_cache.json` as
fallback), with each one's reasoning levels; the core validates the name and the levels (`Effort` knows
`low`...`max`: `ultra` and `persistent` aren't chosen from the chat).

**Attachments.** Images go as `localImage` (Codex reads them from disk and passes them to the model as
`input_image`) if the model accepts them (`inputModalities`, read from `model/list`); the other files stay
as paths in the text (`compose`). A message with only an image appears as "[image]".

**Mapping** (`items.rs`, `mapping.rs`). The elements have ids `user:`, `text:`, `reasoning:`, `tool:` +
`item.id`; `turn:<id>` for the end of turn, `permission:<request id>`, `question:<request id>`,
`todo:<turn id>`. The tools have the names the frontend recognises per category: `exec_command` (title =
the command read from Codex's actions, input = the real line with the shell), `apply_patch` (real diffs:
for a new or removed file the server sends the whole content, for a modified one the `@@` blocks without
a header; the adapter turns them into unified diffs with paths relative to the working folder),
`mcp__<server>__<tool>`, `web_search`, `view_image`, `subagent`. `agentMessage` and `reasoning` are born
at the first delta (a message or reasoning without text doesn't appear) and close at `item/completed`;
the summary's parts are separated by a blank line. `turn/plan/updated` → `Todo`. `thread/tokenUsage/
updated` → `TurnEnd` usage: the growth of the thread's total in the turn. Errors with `willRetry` are a
single notice per turn that updates itself; the final error is a `Notice` and the turn `Failed`. An
identical notice isn't repeated. **Unknown notifications and fields are ignored**; the names are in
`wire.rs`, `items.rs`, and `mapping.rs`.

**Losses and limits.**

- The reasoning's raw text is shown only if the model doesn't send a summary; durations, cached tokens,
  and the commands' classifications are lost; generated images and web searches have only title and
  state.
- The message queue (`thread/queue/*`), the plan (`collaborationMode`), and sub-agents aren't handled.
- In WSL there's no chat (port not tested); Codex workers remain without chat (separate task).
- A hand-typed `codex` in the terminal and a custom launch remain without chat.
- "Allow for the session" has the label "Always allow" in the frontend: for Codex it only applies to the
  session.
- An app that exits badly (crash) leaves its tabs' servers alive: they listen only on `127.0.0.1` and
  with their token.
- With a real account's data the server can send things not seen here (a real model's `apply_patch`, a
  long command's streaming output, raw reasoning).

**Fixtures.** `agents/codex/chat/tests/fixtures/*.jsonl` are real Codex 0.178.0 streams recorded with a
local fake provider (`codex app-server` with `model_provider` on `127.0.0.1`, temporary `CODEX_HOME`): a
text-only turn, commands with an accepted and a refused approval, `apply_patch` for a new, modified, and
removed file, a turn failed after five attempts. To record new ones from the app: launch a debug build (in
release the variable is ignored) with `CLI_COMPANION_CODEX_RPC_LOG=<file>` and use the chat: every server
message is appended to the file (one JSON line; it contains the conversation's content, local trials
only). The tests' fake server (`tests/fake_server.rs`) speaks WebSocket on `127.0.0.1`, with the token.

### Summary: what Codex declares

| Contract | Outcome | Why |
| --- | --- | --- |
| `package` | Yes | `cli-companion` profile (MCP + hooks) and skills in Codex's folder |
| `hook-events` | Yes | `SessionStart`, `Stop`, `PermissionRequest`, `SessionEnd` |
| `session-resume` | Yes | `codex resume {id}` |
| `automation` | Yes | `codex --no-daemon --profile cli-companion --sandbox ... "<prompt>"` |
| `usage-limits` | Yes | `app-server --stdio`, `account/rateLimits/read` |
| `models`, `effort` | Yes | `model/list` of a tab's server, or `models_cache.json` |
| `interactive-launch` | Yes | with `--model` and `-c model_reasoning_effort=...` |
| `assistant` | Yes, from 0.179 | `app-server` over stdio, isolated ephemeral conversation, tools run by the app |
| Headroom proxy, usage, input profile, startup dialogs | No | — |
| Chat | Yes, shared `app-server` server over WebSocket | Codex 0.178 or later, Windows and native Linux only |

### What was verified and what wasn't

Verified with Codex 0.178.0 on Windows (CLI, fake provider, temporary `CODEX_HOME`): `app-server` over
WebSocket with `--ws-token-sha256` (and with the token file), the handshake and the frame format, two
clients on the same server (thread discovery, `no rollout found`, resume, pending request recapitulated,
`serverRequest/resolved`), `clientId` in `userMessage`, `thread/turns/list`, `thread/settings/update` with
`experimentalApi`, `item/fileChange/*` with `apply_patch` (new, modified, removed file) and their
approval, errors with retries, the `-c` overrides passed through `cmd /c` (MCP, four hooks) and the trust
with `hooks.state` (the hooks start), the fingerprint's equality between `-c` and `config.toml`.

The answers to the user's requests were verified with the server of Codex 0.167.0-alpha.4.1 on Windows
(`app-server` on stdio, fake provider, temporary `CODEX_HOME`, features `default_mode_request_user_input` and
`request_permissions_tool` turned on): two questions with an option and a free text, extra permissions for the
session, the consent for an MCP tool, and the form of an MCP server. Their requests are the fixture
`requests.jsonl`. The schemas of these answers are the same in the sources of 0.178.0. The old approvals
(`execCommandApproval`, `applyPatchApproval`) were tested only with the fake server.

**To try in the app** (it couldn't be compiled nor open a PTY): the `--remote` TUI in the app's PTY
(ConPTY) with resizing and Ctrl+C; the rewritten line (also a resume and with `--model`/`-c
model_reasoning_effort`, if the remote TUI applies them); whether the TUI shows model, reasoning, and mode
changed from the chat; file and command permissions with a real account; `/new`, `/resume`, and `/fork`
with the chat open; the pasted image; tab close (server terminated) and app exit; the tab with an
unsupported Codex version; WSL.
