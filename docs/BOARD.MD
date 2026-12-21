# Tasks Manager (v0.12)

Every workspace has a **task queue**. There is no longer an orchestrator: there are three actors
that don't talk to each other, plus the optional Project Manager.

| Actor | What it does |
|---|---|
| **Task Intake** (Bot `intake`, LLM) | The user talks to it. It explores the repository, writes a complete spec, and **proposes** it (`propose_tasks`). The user accepts or discards it from the UI. It receives no events and is never woken. |
| **Project Manager** (Bot `project-manager`, LLM, optional) | Only with the Project enabled (see [PROJECT.MD](PROJECT.MD)). The user talks to it for the long term: picture of the situation, inbox triage, roadmap, milestones, goals, and decisions, which it **proposes** (`propose_project_changes`); it breaks ready goals into tasks with the same method as Intake and **proposes** them with `goal` (`propose_tasks`). Like Intake, it receives no events and is never woken. |
| **App** | Deterministic scheduler: starts the "To do" tasks in order, respecting dependencies, slots, time windows, and delivery mode; prepares and cleans up worktrees; collects the outcome. It never decides anything. |
| **Worker** (LLM) | `get_task`, works, **delivers on its own** according to the workspace mode (commit, push, PR, merge), then `complete_task`. If it needs the user it asks in its terminal. |

Principle: simplicity. No owners, no event queue, no waking, no external integration. A finished task
is already delivered.

Where the code lives: the model, lifecycle, scheduler, and view are in the pure `board/` module;
worker state, effect execution (git, worktrees, E2E, saving), and the MCP tools' RPC are in
`automation/`; delivery and repository settings are in `workspaces/`. The module map and flows
(startup, hook → event, task from proposal to delivery) are in [DESIGN.MD](DESIGN.MD).

Approved visual reference (mockup): artifact "Tasks Manager mockup" (terminal views + panel, Kanban,
List, Global); the mockup sources aren't in the repository.

Language: everything the model reads (plugin skills, MCP tool descriptions, RPC errors, worker
instructions, Stop hook reminders, launch prompts) is **in English**. UI and documentation remain in
Italian. A task's text (title and spec) is in the language of the conversation with Intake.

## What was removed (compared to v0.11)

- Orchestrator: `Orchestrator` role, board owner, event queues, `get_events`, waking (`Wake`, `Type`),
  on-demand and automatic orchestrator, ORCH badge, "Orchestrator" quick launch, `orchestrate` skill,
  `automation_orchestrator_open` command, `start_board_orchestrator`.
- Ad-hoc tools: `spawn_session`, `list_sessions`, `send_message`, `close_session`, `whoami`,
  `list_agents`.
- Workflow: `workflow.md`, `workflow` skill/wizard, `get_workflow`, `save_workflow`, Settings →
  Workflow page, `workflow_get`/`workflow_save` commands.
- Requests: `ask_user`, the Requests box (`RequestsPanel`), `answer_user_request`,
  `decide_user_request`, `dismiss_user_request` commands. `propose_settings` already existed in
  v0.11 as a request; today it's back in another form (see "Settings proposals").
- Board: `submit_plan`, `get_board`, `set_task_status`, `set_board`, integration branch,
  `base_branch`/`base_branches` of the board, `integrations`, `owner`, `requests`, the
  `review`/`blocked`/`cancelled`/`backlog` columns, `touches`, `isolation`, `held`, `external`,
  `orchestrator_note`, `priority`, per-task `permission_mode`, events `plan_completed`,
  `user_action`, `start_failed`.
- Worker: `report_fact`, `request_help`.
- Workspace: `auto_orchestrate` (replaced by `use_schedule`), `worktree_setup` (migrated into the repo
  hooks, see below).

Remaining: worktrees and per-repository hooks (`RepoConfig`), per-task `repo` field (multi-repo),
worker permissions/rules/model, Workspace rules, time windows (gate only), prevent standby, end-of-work
notifications for normal terminals.

## Data model

File: `<app_data>/boards/<workspace_id>.json` in the `{ "schema_version", "data" }` envelope (see
"Files on disk: schema, migration, and recovery"), atomic write, coalesced saving (max 1/s per board)
as today. The block below is the content of `data`. Serde `snake_case`; unknown fields of old files
are ignored (no `deny_unknown_fields`).

```jsonc
{
  "workspace_id": "ws-...",
  "max_parallel": 3,      // 1..=16: parallel workers (applies only in parallel mode)
  "paused": false,        // queue paused: no new starts
  "updated_at": 0,
  "tasks": [ /* Task, array order determines the project queue, rank determines the global queue */ ],
  "proposals": [ /* pending Proposal */ ]
}
```

Task:

```jsonc
{
  "id": "delivery-modes",   // ^[a-z0-9][a-z0-9-]{0,39}$, unique in the board
  "title": "Delivery modes",             // 1..=80
  "task": "...",            // spec for the worker, 1..=100000
  "depends_on": ["task-schema"],         // existing ids, no cycles, max 50
  "kind": "work",           // work | review | plan (default work, see "Review tasks" and "Planning tasks"); a review requires at least one dependency; plan is created only by the app
  "e2e": false,             // true = must pass the repository's E2E tests; omitted if false (see "E2E tests")
  "origin": "review-x",     // only fixes queued by a reviewer: id of the review (omitted if absent; the UI shows "Fix of <title>")
  "no_git": false,          // true = the task's folder isn't a git repository: free mode (see "Folders without git"); omitted if false; decided at creation/acceptance, reread at start
  "repo": null,             // folder relative to the root; null = the root (multi-repo)
  "agent": "claude-code",   // always set: resolved at creation (task agent, then workspace, then global default) and doesn't change with defaults
  "model": null,            // null = the workspace's worker model
  "bot": "general",         // Bot running the task (omitted in old tasks, which behave as before); agent, model, effort, and skill below are the snapshot taken at acceptance
  "effort": null,           // Bot effort, omitted if absent; at start it goes into AutomationRequest.effort: a level unsupported by the agent is ignored with a note on the task
  "skill": null,            // the Bot's SkillRef, omitted if absent; the worker loads it first (see get_task)
  "rank": 2048,             // optional global position, lower ranks first
  "status": "queued",       // queued | standby | running | done | failed
  "fail_reason": null,      // only if failed, omitted if absent: worker_failed | worker_exited | stopped | interrupted | start_failed (written by the transition that takes the task to failed; cleared by "Retry"; tasks failed before it existed stay without: unknown reason, the UI shows nothing)
  "worker_status": null,    // starting | running | background | needs_input | idle | awaiting_answer | delivering | ... (see "Worker phases")
  "session": null,          // the current worker's tab
  "questions": [],          // TaskQuestion: history of the worker's questions to the user (ask_user), omitted if empty; last 20 (the oldest fall out), not cleared by attempts
  "attempts": 0,
  "previous_attempt": null, // { summary?, note? } of the failed attempt, after "Retry"; read by get_task
  "worktree": null,         // { path, branch, base, setup_done } only in parallel mode
  "last_report": null,      // last brief report (200)
  "note": null,             // app note: start error, "interrupted: ...", "stopped by the user", ...
  "report": null,           // TaskReport
  "e2e_run": null,          // E2eRun: last E2E run of the attempt (omitted if absent); cleared at every new attempt
  "created_at": 0, "updated_at": 0, "started_at": null, "finished_at": null
}
```

TaskQuestion (from `ask_user`; optional fields omitted if absent):

```jsonc
{
  "id": "q-<attempt>-<n>", // n = position (from 1) among that attempt's questions
  "attempt": 1,             // the task's `attempts` when it was asked
  "text": "...",            // 1..=2000 characters (QUESTION_MAX)
  "options": ["..."],       // suggested answers: max 5 (OPTIONS_MAX), 1..=80 characters (OPTION_MAX), on one line, unique
  "asked_at": 0,
  "answered_at": 0,         // present = closed
  "answer": "..."           // text delivered by the app until 0.31 (max 4000, ANSWER_MAX); from 0.32 the answer is given in the terminal and the field is absent
}
```

The constants live in `board/question.rs` and are the same as the MCP tool schema. The last 20
questions per task are kept (`QUESTIONS_KEPT`). At most one is pending (without `answered_at`).

TaskReport (from `complete_task`):

```jsonc
{
  "status": "completed",    // completed | failed
  "summary": "...",
  "commit": "abc1234",      // optional
  "pr_url": "https://...",  // optional (PR mode)
  "files_changed": [], "tests": [{ "command", "result": "passed|failed|not_run", "details" }],
  "follow_ups": [],
  "diffstat": "...",        // computed by the app when there's a worktree
  "verdict": "passed",      // only completed reviews: passed | issues (omitted if absent)
  "findings": [],           // only reviews: problems (with issues) or suggestions (with passed); omitted if empty
  "e2e": null               // E2eRun: last E2E run at complete_task time (any kind); omitted if absent
}
```

E2eRun (the same type in `Task.e2e_run` and `TaskReport.e2e`; optional fields omitted if absent):

```jsonc
{
  "run_id": "e2e-<millis>-<n>",
  "status": "running",      // running | passed | failed | error
  "started_at": 0, "finished_at": 0, "duration_ms": 0,
  "junit": "out/junit.xml", // path of the configured report
  "code": { "commit": "...", "tree": "...", "changes": "..." }, // fingerprint at start (see "E2E tests")
  "totals": { "tests": 0, "passed": 0, "failed": 0, "skipped": 0, "flaky": 0 }, // flaky only if the report exposes it
  "failed_tests": [{ "name": "...", "file": "...", "message": "..." }], // file optional; max 20
  "error": "...",           // max 1000 characters: start failed, timeout, cancelled, invalid report, exit != 0 with a clean report
  "output_tail": "..."      // last 4000 characters of output: only if the command started and finished but the report is missing/unreadable/invalid/without tests, or exit != 0 with a clean report
}
```

Proposal:

```jsonc
{
  "id": "p-<millis>-<n>",
  "source_tab": "tab-...",  // tab of the Intake that proposed it
  "created_at": 0,
  "source_task": "review-x", // optional: review or planning task whose worker proposed it
                             // (omitted if absent); in that case source_tab is that worker's tab
  "tasks": [ /* TaskSpec: id, title, task, depends_on, repo, agent?, model, kind, e2e */ ]
}
```

Limits: 200 tasks per board, 20 tasks per proposal, 20 pending proposals per board. The 200 limit
counts unfinished tasks (`queued`, `standby` and `running`): `done` and `failed` tasks stay as
history and don't count.

### A task's agent and model

- **`agent`** is an integration id (see README, "Coding-agent integrations", and DESIGN.MD,
  "Integrations: state, resolver, and readiness"). At creation (accepted proposal, manual creation,
  `propose_tasks`) the app resolves it with `resolve_agent(task, workspace, global)` for the *worker*
  use: it must be registered, enabled, and declare automation. A `TaskSpec` without `agent` takes the
  workspace's (`Workspace.agent`), then the global default. Once written it no longer follows the
  defaults. Files created before the field was introduced receive it on load (`Board::sanitize`: the
  global default).
- **`model`** is a name from *that* agent's catalogue (for Claude Code an alias or an id, for
  OpenCode `provider/model`, e.g. `opencode/gpt-5.5`): the task's agent validates it
  (`ModelCatalog::is_valid`, within the generic `valid_model_shape` that already admits `/` and `:`
  in spec parsing and the MCP schema, without a catalogue only the shape applies). A model the agent
  doesn't accept is refused: `invalid model for <name>: <model>`. Changing the agent with
  `update_task` rechecks the model too. Those who don't indicate it (`null`) use the workspace's
  worker model for that agent (`worker_agents[<agent>].model`), then the agent's default (`None` =
  the app passes no model).
- **Bot.** Every task proposed by Intake, planner, and reviewer names a Bot (`bot`, required in
  `propose_tasks`). At acceptance (`Board::check_specs`) the Bot is resolved (`bots::resolve`) and
  agent, model, effort, and skill are copied into the task: a snapshot, so changing or deleting the
  Bot doesn't touch the queued tasks. The spec's `model`, if present, overrides the Bot's; `agent`, if
  present, must match the Bot's (error otherwise). An unknown or disabled Bot, or one whose skill the
  agent can't load, is refused. UI creations (`task_create`, `task_update`) and the `plan` of
  `create_plan_task` don't require the Bot. Tasks without `bot` (including those already in files)
  behave exactly as before, with no migration.
- **Bot task kinds.** `AgentBot.kinds: TaskKind[]` (`bots.json` v3, order `work`, `review`, `plan`,
  no duplicates) are the automatic task kinds the Bot can run; `[]` = interactive-only Bot (tabs and
  launches), never for a task. The role's behaviour always comes only from `kind`: `kinds` only
  decides which Bots can be chosen. Defaults: `general` `[work]`, `reviewer` "Reviewer" `[review]`,
  `planner` "Planner" `[plan]` (`strong` tier, `high` effort, no skill), `quick-answer` "Quick
  Answer" `[plan]` (`standard` tier, `low` effort, skill `code-answer`), `bug-fixer` "Bug Fixer"
  `[work]` (`strong` tier, `high` effort, skill `bug-fix`), `researcher` "Researcher" `[plan]`,
  `test-writer` "Test Writer", `docs-writer` "Docs Writer", and `refactorer` "Refactorer" `[work]`,
  `git-operator` "Git Operator" and `release` "Release" `[work]` (off by default), `intake`, `setup`,
  `skill-wizard`, `project-manager` `[]` (full table in "Plugin skills and Bots"); restoring a default
  also resets its `kinds`, and the user can widen General's. Migration 2→3 gives `[work, review,
  plan]` to derived and user Bots (`custom-*`), adds Reviewer and Planner once (a deleted Bot doesn't
  come back, a taken name becomes "Reviewer 2"…); migrations 3→4 and 4→5 add Quick Answer and Bug
  Fixer and make General's and Planner's `task` exclusive, 5→6 adds Researcher, Test Writer, Docs
  Writer, and Refactorer, 6→7 adds Git Operator and Release, off. The check, with no fallbacks,
  applies in `Board::check_specs` (proposals, acceptance, UI tasks with a Bot), in `update_task` when
  the patch changes the Bot or the `kind` (with only `kind` the snapshot stays, the task's Bot is
  checked), and therefore also in the verification of `request_task_update` before the card: "task
  '<id>': bot <name> cannot run <kind> tasks: choose a bot whose kinds include <kind> (see
  get_workspace_settings.bots)". Queued or finished tasks aren't revalidated.
- **Starting with effort and skill.** `AutomationRequest.effort` receives the task's effort; if the
  agent doesn't support it, `automation_command` discards it and the warning ends up in the task's
  note. With a skill the invocation comes from the agent's contract (`PluginSkills`/`UserSkills::
  skill_name`); if the agent can't provide it, the start fails with a note. A user skill that no
  longer exists blocks the start (`the skill <name> of bot <bot> no longer exists: choose it again in
  the bots settings or change the task's bot`): no silent fallback.
- **Wait reason.** A `queued` task whose agent isn't ready in the workspace target is never a
  candidate (even with all dependencies `done`): it doesn't fail, takes no slot, and starts on its
  own as soon as the agent is `ready`. The reason is `agent_unavailable: { agent, reason }` in the
  view (`TaskView`, and in the `list_tasks` rows), with `reason` = `not-found` (agent not detected in
  the target), `not-installed` (package missing), `outdated` (package to update), or `disabled`
  (integration disabled). The field is absent if the agent is ready, if readiness is still being
  checked, or if the task isn't `queued`. Different from `waiting_on`, which lists the dependencies
  not yet `done`.
- A task with a disabled agent stays editable (title, spec, dependencies); the agent is rechecked
  only if the patch contains `agent` or `model`.

### States and UI

| status | UI | notes |
|---|---|---|
| `standby` | **Standby** | Held until the user releases it. Dependents wait for it. It counts toward the board limit and never starts automatically. |
| `queued` | **To do** | starts when: queue not paused, window open (if the workspace uses it), all dependencies `done`, free slot. With dependencies not `done` the view exposes `waiting_on`; if one of them (even indirectly) is `failed` it also exposes `blocked_by`. |
| `running` | **In progress** | with `worker_status` `needs_input` or `idle` the view exposes `attention: true` → "Needs attention" badge. With `worker_status` `awaiting_answer` the worker is waiting for the answer to a question: it's "waiting for the user" but **not** `attention` (no badge, the Task panel and the Tasks Manager show it as "Awaiting an answer"). |
| `done` | **Done** | delivered. Terminal. Unblocks dependents. |
| `failed` | **Failed** | `fail_reason` says why in a structured way (see below), `note`/`report.summary` the detail. "Retry" puts it back in the queue and clears `fail_reason`. |

`fail_reason` is written by the transition that takes the task to `failed` (`Outcome::Failed` of
`TaskEvent::Finish`):

| `fail_reason` | Transition | UI |
|---|---|---|
| `worker_failed` | `complete_task` with `status: "failed"` (or `blocked`) | "The worker gave up" |
| `worker_exited` | tab closed or agent exited without a report (also: the worker never called `get_task`) | "Worker exited without a result" |
| `stopped` | the user presses Stop | "Stopped by the user" |
| `interrupted` | app restart with the task in progress | "App restarted" |
| `start_failed` | git, setup, precondition, skill no longer existing, start not finishing in time | "Start failed" |

It's for whoever reads the queue (user and agents) to understand whether retrying makes sense. It's
independent from `FailCause` (which only governs reopening a task whose session ended, `Reopen`). On
the wire it's `snake_case`, in the board file it's a flat field omitted if absent; a `Reopen` removes
it, because the task returns to `running`. No migration deduces it from the notes of already-failed
tasks.

The states live in an enum (`TaskState`, `board/state.rs`) carrying the data valid only in that
state, and are changed only with a transition (`TaskEvent` applied by `Task::apply`,
`board/lifecycle.rs`): no other code writes state, attempts, note, or last report. `running` has two
phases: **preparing** (the app creates the worktree and runs setup, the task has `worker_status:
starting` and no `session`; a heartbeat keeps an eye on it via the start watchdog) and **worker
alive** (`session` = the tab, `worker_status` from the hooks). An event concerning an attempt or a
session that's no longer the task's is refused (`Stale`) and changes nothing.

### Worker phases

The queue shows the phase of a `running` task with a single list: **Prepare · Work · Verify ·
Deliver**. The phases aren't task states (`TaskStatus` stays `queued | standby | running | done | failed`,
`board.json` and the MCP tools don't change shape): the frontend view (`TaskView`) exposes `phase`,
derived and never saved (`preparing | working | verifying | delivering`, absent outside `running`;
`board/phase.rs`). `to_json`, i.e. the JSON of `get_task_details` and `update_task`, removes it.

| phase | when |
|---|---|
| `preparing` | `RunPhase::Preparing`: the app creates the worktree and runs setup (`worker_status: starting`, no `session`) |
| `verifying` | an E2E run of the task is in progress (`e2e_run.status: running`): only if the worker calls `run_e2e` |
| `delivering` | `worker_status: delivering`, or a `work` task flagged E2E with the last run `passed` |
| `working` | every other case with the worker alive |

`worker_status: delivering` (`WorkerActivity::Delivering`) says the work is verified and the worker
delivers (commit, push, PR, merge) before `complete_task`. Delivery is done by **the worker**, not
the app: the app sees it only when a signal it knows says so. Today that's the passed E2E run of a
`work` task with `e2e: true` (`WorkerSignal::DeliveryStarted`, from `Registry::finish_e2e`): the
delivery steps put E2E right before the push. A new `run_e2e` (after a rebase) interrupts it
(`DeliveryEnded`: back to `running`). Delivery is entered only from `starting`, `running`, or
`background`; a permission or a question mid-delivery takes `worker_status` to
`needs_input`/`awaiting_answer` as always, while `phase` stays `delivering` as long as the last run
is `passed`. For tasks without E2E the app has no signal and the phase stays `working` until the end.
"Waiting for you" (`attention` or `question`) is a mark on top of the phase, not a phase; `delivering`
isn't `attention`.

`BoardView` = board + per task: `waiting_on: string[]` (dependencies not `done`, only for `queued` and `standby`),
`blocked_by: string[]` (only for `queued` and `standby`: the `failed` tasks it depends on, directly or not; never on
disk; empty if not blocked), `attention: bool`, `question?: TaskQuestion` (the pending question, if
any; the UI shows it in the task detail, "Worker question"), `allowed_actions`, `can_edit`,
`can_reorder`, and `cascade` (see "Allowed actions"); + `rev` monotonic (as today), `schedule_blocked:
bool` (window closed for a workspace that uses windows), the workspace's `delivery` (convenience for
the UI), and `limits: { max_parallel: { min, max } }` (the `max_parallel` bounds, the same ones that
validate `board_set` and `set_board`: the UI reads them from here).

### Task badges

Cards and rows show few badges; each derives from a task field and, where indicated, changes what the
worker does or what can be chosen. They appear in `KanbanCard`, `ListRow`, `TaskDetail`, `TaskNode`,
`PanelQueue`, `PanelRunningCard`, and `ProposalCard`.

| Badge | Data source | Effect |
|---|---|---|
| **Review** | `kind: review` | Reviewer role: `get_task` with `reviewed_tasks`, no delivery, verdict and `findings` required; `propose_tasks` (without approval: fixes enter the queue right away), `list_tasks`, `get_task_details`, and `get_workspace_settings` but no `ask_user`; at least one dependency (the reviewed tasks); `ReviewDone` notification. Needs a Bot with `review` among its `kinds` (`Reviewer`) |
| **Planning** | `kind: plan`, only tasks created by the app (`create_plan_task`) | Planner role: isolated worktree always, doesn't occupy the repository in the scheduler, no setup, delivery, commit, or E2E; `list_tasks`, `get_workspace_settings`, and `ask_user`; `PlanWithoutProposal` notification if it ends without a proposal. The `kind` is reserved to the app. Needs a Bot with `plan` (`Planner`) |
| **Fix of <review>** | the task's `origin` (the review's id; the UI looks up its title in the board, otherwise shows the id) | Informational only: the task is a fix queued by a reviewer (Kanban, List, detail) |
| **Verified** / **Problems found** | verdict of a `done` review's report | Informational only: the `findings` are read in the detail |
| **E2E required** / outcome | the task's `e2e` and the last run (`e2e_run` or `report.e2e`) | "E2E required" until the flagged task has never run E2E, then the outcome (see "E2E tests") |
| **Bot** (name) | the task's `bot` (snapshot at acceptance); absent in old tasks | Says who runs the task; the Bot selector offers only enabled Bots with that `kind` |
| **Agent** | the task's `agent` (snapshot from the Bot, or from the workspace in tasks without a Bot) | Agent that launches the worker; with a Bot it isn't chosen separately |
| **Needs attention** | the view's `attention` (`running` task) | The worker waits for the user: it's a state, not a kind |
| **waiting for X** / **waiting for N tasks** | the view's `waiting_on` (dependencies not `done`) | The `queued` task starts when they're all `done` |
| **blocked by X** / **blocked by N tasks** | the view's `blocked_by` (a `failed` task it depends on, even indirectly) | The `queued` task won't start until the failed one is retried or marked done; replaces "waiting for …" (Task panel, Kanban, List, graph node; the detail has the "Blocked" section) |
| Failure **reason** | `fail_reason` of the `failed` task | "Stopped by the user", "App restarted", "Start failed", "The worker gave up", "Worker exited without a result"; absent in tasks failed before the field |
| Repository | the task's `repo` | Repository it works in (absent = root) |

Kind and Bot: `work` → `General` (or a Bot with `work`), `review` → `Reviewer`, `plan` → `Planner`.
In the forms, changing the kind keeps the chosen Bot if it runs it, otherwise it moves to the kind's
default with an inline warning.

### Allowed actions (`allowed_actions`, `can_edit`, `can_reorder`, `cascade`)

What can be done to a task depends only on its state; the table is a single one (`permits` in
`board/lifecycle/actions.rs`) and the operation guards, the error messages, and the view read it.
`TaskAction` is the action of `task_action`, `snake_case` on the wire: `retry`, `retry_standby`, `standby`, `release`, `mark_done`, `stop`,
`delete`, `delete_cascade`, `to_top`.

| status | actions | edit (`can_edit`) | reorder (`can_reorder`) |
|---|---|---|---|
| `standby` | `release`, `delete`, `delete_cascade` | yes | no |
| `queued` | `standby`, `to_top`, `delete`, `delete_cascade` | yes | yes |
| `running` | `stop` | no | no |
| `done` | none | no | no |
| `failed` | `retry`, `retry_standby`, `mark_done`, `delete`, `delete_cascade` | yes | no |

Every task in the view carries, after the task fields, `waiting_on` and `attention` plus:

- `allowed_actions: TaskAction[]`: the table, narrowed by the board context to what would succeed
  right now (`delete` only if no non-`done` task depends on it; `delete_cascade` only if there are
  dependents and no task to remove is `running`). The UI can show the buttons from this list instead
  of re-deriving them from the state: the frontend has no transition table of its own;
- `can_edit: bool`: the task can be modified (`task_update`);
- `can_reorder: bool`: the task can be reordered (`task_move`); the UI uses it for drag-and-drop;
- `cascade: { dependents: string[], running: string[] }`: what "Delete all" would remove.
  `dependents` are the non-`done` tasks that depend on the task, directly or not (the task excluded);
  `running` are the `running` ones among the task and its dependents. Empty for states that can't be
  deleted. The same computation (`board/cascade.rs`, a reverse-dependency index built once per view)
  serves `delete_cascade`, so the view and the action can't diverge;
- `blocked_by: string[]`: for a `queued` or `standby` task, the `failed` tasks it depends on, directly or not (in
  queue order, never on disk). The same reverse-dependency index computes it: for each `failed`, its
  `queued` and `standby` dependents. A `done` task in between breaks the chain (it stays as is). Different from
  `waiting_on`, which stays the list of dependencies not `done`; a task whose dependency is only
  `queued` or `running` isn't blocked.

### Files on disk: schema, migration, and recovery

The file `<app_data>/boards/<workspace_id>.json` uses the app-wide envelope (the `store` module):

```jsonc
{ "schema_version": 6, "data": { /* the board, as in "Data model" */ } }
```

The current version is the number of migration steps (`BOARD_MIGRATIONS` in `board/persist.rs`);
today it's **6**. A file without an envelope is version 0: the format written by the app up to v0.12
and that of v0.11 (same fields, plus removed states and fields). Step 1 → 2
(`board/legacy_settings.rs`) moves the worker fields of settings proposals into `worker_agents`; step
2 → 3 (`v2_to_v3`, `board/legacy_goals.rs`) adds `goals: []` to v0.26 files, and step 3 → 4
(`v3_to_v4`, same file) removes every trace of goals, a feature later deleted: the `goals` list, the
`kind: "deliver"` tasks (and their ids from the `depends_on` of tasks and proposals), `goal`/`round`
from tasks and `goal`/`goal_id`/`auto_fix_hold` from proposals. The other tasks of the goal remain
loose tasks, with their state. The old archive files `*.goals.*` on disk are ignored; the leftover
worktrees of the removed `deliver` tasks stay on disk, no longer managed.

Steps 4 → 5 (standby) and 5 → 6 (global rank) bump the version without rewriting task data.
After loading all boards, `Registry::rank_unranked` appends unranked waiting tasks in sidebar
order, then array order. The first timer pass saves the changes. Older apps set newer boards
aside to avoid discarding ranks or misreading standby tasks.

**Migration (`v0_to_v1`, `board/legacy.rs`).** A pure function on the file's JSON, without a clock
and without app state; on v0.12's format it changes nothing. For v0.11 files:

- `queued` (also `held`) → `queued`; `done` (also `external`) → `done`; `running` stays `running`;
- `review` → `failed` with the note `completed but not integrated (board v0.11): retry to let the
  worker deliver it`;
- `blocked`, `failed` → `failed`;
- `cancelled` → removed (and taken out of the others' `depends_on`);
- `report.status` `blocked` → `failed`;
- `session` and `worker_status` of non-`running` tasks → absent (worker tabs aren't restored);
- `kind` absent (tasks and proposals' `TaskSpec`) → `work`; `source_task`, `verdict`, and `findings`
  absent → none;
- removed fields are ignored; `requests`, `owner`, `integrations` & co. disappear at the next save.

A task `failed` by migration without `finished_at` takes it from `updated_at`. After the migration the
value invariants are applied (`Board::sanitize`): `max_parallel` between 1 and 16, an `agent` per task
(the default if missing); an empty `workspace_id` makes the file unusable.

**Recovery after restart (`Board::recover_after_restart`, `board/recovery.rs`).** Distinct from
migrations and applied on every load, even of an already current-version file: no worker survives the
app, so every `running` task (preparing or with a worker) becomes `failed` with the note
`interrupted: the app was restarted` and `finished_at` = now, and every still-`running` E2E run (the
task's and the copy in the report) becomes `error` with the same text. Returns how many tasks it
recovered; running it again changes nothing.

**Read errors.** Handled by `store`, per workspace: a corrupt, non-migratable, or newer-version file
is never deleted nor overwritten, but renamed `<workspace_id>.json.bak-<YYYYMMDD-HHMMSSmmm>` (the last
5 are kept); the board restarts empty and the frontend receives a `store-warning` (`store_warnings`
command). A file that can't even be read stays where it is and that board's saves are refused (with a
log error) until the app restarts. The old `<id>.json.bak` no longer exists.

### Archive of concluded tasks

The board holds at most `MAX_FINISHED_KEPT` = 200 concluded tasks (`done` and `failed`): at every
publication (`flush_one`) the oldest by `finished_at` beyond the 200 most recent leave the board
(`Board::take_archivable`, `board/archive.rs`). Those with a `worktree` (still to clean up or reuse
with "Retry"), those a non-`done` task or a pending proposal depends on, stay even beyond the cap;
references to exited tasks disappear from the `depends_on` of those remaining.

Exited tasks end up in `<app_data>/boards/archive/<workspace_id>.jsonl`, one JSON line per task
appended to the file (the folder and file are created the first time):

```jsonc
{"schema_version":1,"data":{ /* the task, as in "Data model" */ }}
```

The archive is written before the save of the board without those tasks (`Effect::Archive` before
`Effect::Publish`, applied by `Host::archive_tasks`): if the app crashes in between, the tasks stay
in the board file and, for one line, also in the archive. If the archive write fails, the error goes
to the log with the task ids and the tasks **aren't lost**: they return to the bottom of the board in
memory and in the file that the next `Publish` saves (the view sent to the frontend stays the one
without them), and the next real change archives them again (`Registry::restore_unarchived`). The
archive is no longer read by the app; it's deleted together with the board (`delete_board`, workspace
removal).

## Delivery (workspace setting)

New workspaces copy delivery and worker permission defaults from Settings → App → Workspaces, where
the same values can also be applied to all existing workspaces.
Factory defaults are `commit` and `accept-edits`. Later changes leave existing workspaces intact.

New `Workspace` field `delivery` (`#[serde(default)]`), Tauri command `set_delivery(id, delivery) ->
Workspace`:

```jsonc
{
  "mode": "commit",        // "pr" | "local_merge" | "push" | "commit"   (default "commit")
  "parallel": false,       // only for "pr" and "local_merge"
  "merge_method": "squash" // only for "pr": "squash" | "merge" | "rebase"
}
```

| Mode | parallel = true | parallel = false |
|---|---|---|
| `pr` — branch + push + PR + merge (`gh`) | worktree per task, up to `max_parallel` | branch in the repo checkout, 1 worker per repo |
| `local_merge` — branch + rebase + fast-forward of the local base | worktree per task, up to `max_parallel` | branch in the repo checkout, 1 worker per repo |
| `push` — commit on the current branch + `pull --rebase` + push | — | repo checkout, 1 worker per repo |
| `commit` — only commit on the current branch | — | repo checkout, 1 worker per repo |

"Repo checkout" = `<root>` or `<root>/<repo>`. The mode applies to all the workspace's repos.
Changing it doesn't touch already-`running` tasks.

### Base branch

For the modes with a branch: `repos[repo].base_branch` → (only `pr`) `origin`'s default (`git
symbolic-ref --short refs/remotes/origin/HEAD`, without `origin/`) → the repo checkout's current
branch, resolved **at task start**. For `push`/`commit`: the current branch.

### Worktree (parallel modes only)

As today: `<repoDir>/.worktrees/<task-id>`, branch `task/<task-id>`, `.worktrees/` in
`info/exclude`, repo hooks (`copy_ignored`, `setup`) after creation, `setup_done`, reuse on retry, a
5-minute watchdog, 120 s git timeout, WSL via `wsl.exe -e`.
- The **hooks** `setup` and `cleanup` run with the app's process runner (`automation/process.rs`, the
  same as E2E): of the output only the last 64 KiB per stream are kept and, on timeout, the whole
  process tree is killed (see "E2E tests", Cancellation).
- **Reviews** (`kind: "review"`) receive the worktree from the base like any task (`task/<id>`);
  cleanup on `done` also works without commits on the branch (worktree removed, branch deleted).
- **Planning tasks** (`kind: "plan"`) have a `task/<id>` worktree from the base **in every mode**,
  even in those without worktrees (see "Planning tasks"): no `setup` hook (they only read code), no
  `local_merge` precondition on the checkout, same cleanup on `done`. Exception: plans and tasks in a
  folder without git (free mode, see "Folders without git"): no worktree, no branch, nothing to clean.
- `pr`: before creation `git fetch origin <base>` (60 s cache, as today) and worktree from
  `origin/<base>` if it exists, otherwise from the local `<base>`.
- `local_merge`: worktree from the local `<base>`. **Precondition** at start: the repo checkout must
  be on branch `<base>` (needed for the fast-forward); otherwise the task fails at start with the note
  `local_merge needs <repoDir> checked out on <base> (now on <x>)`.
- Cleanup when the task becomes `done`: the repo's `cleanup` commands, `git worktree remove` (`--force`
  if `remove_force`), then `git branch -D task/<id>` for `pr` (the merge is squash/rebase server-side:
  delivery is confirmed by the worker) and `git branch -d task/<id>` for `local_merge`. Errors become
  warnings in the `note`, never blocking. A `failed` task keeps worktree and branch for retry.
  A worktree left over from a version with goals, on a `goal/<id>` branch, is removed but the branch is
  never deleted (it may hold never-delivered work): it remains a log warning.
- **Worktree realignment**: cleanup at tab close depends on an in-memory flag, so a crash or app close
  during its delay loses it. At startup (first timer round, after the boards are restored) and then
  every 5 minutes the app compares the boards with `git worktree list --porcelain` of each
  non-archived workspace's repositories with worktree delivery, and cleans up:
  - `done` tasks that still have a worktree and whose tab isn't open (as at tab close);
  - the `task/<id>` worktrees in `<repo>/.worktrees/<id>` that no board task knows (deleted task, lost
    cleanup): always a log warning; they're removed only if they have no uncommitted changes (never
    `--force` as a matter of course, even with `remove_force`) and their branch is always deleted with
    `-d`, even in `pr`: nobody confirmed delivery. If their state can't be read they stay where they
    are.
  - On workspace removal, the worktrees of all its tasks are cleaned up (with the workspace copy taken
    before removal: the store no longer has it).
- All git commands (and `sh` scripts in WSL) go through the process runner: limited output and, on
  timeout, killing the whole tree (in WSL also the Linux processes, marked with `CLI_COMPANION_RUN`).

### In-place mode

No worktree: the worker works in the repo checkout. Before starting the app modifies nothing (no
fetch, no worktree); in the modes with a branch it only reads the base (`base_branch` of the repo,
`origin`'s default for `pr`, the current branch) to write it into the instructions. In serial
`pr`/`local_merge` the worker creates the `task/<id>` branch from `<base>`, delivers, returns to
`<base>`, updates, and deletes the local branch.

### Delivery instructions (text in English, generated by the app)

`get_task` returns `instructions` (common) + `environment` (folder, branch, base, mode) + `delivery`
(the mode's steps). Minimum content per mode:

- **Common** (with `dependencies` in `get_task`, also the line citing them): work only inside `<dir>`;
  never touch other folders; commit only files you changed, never stash/reset/discard changes you did
  not make; do not push or merge unless the delivery steps say so; run the verification the task asks
  for before delivering; when delivery succeeded call `complete_task` with `status: "completed"` (with
  `commit`, and `pr_url` in PR mode); if you cannot complete or deliver (conflict you cannot resolve,
  tests failing, missing tool or auth) call `complete_task` with `status: "failed"` and the reason; if
  you need a decision from the user, ask the question in plain text and end your turn: the user
  answers in your terminal. Workspace rules appended as today.
- **pr, parallel** (worktree on `task/<id>` from `<base>`): commit; `git fetch origin`; `git rebase
  origin/<base>` (resolve conflicts, repeat verification); `git push -u origin task/<id>`
  (`--force-with-lease` after a rebase); `gh pr create --base <base> --head task/<id> --title <title>
  --body <summary>` (if it already exists, reuse it); `gh pr merge <url> --<merge_method>` (if the repo
  requires checks or review use `--auto` and wait for the `MERGED` state with `gh pr view <url> --json
  state`; if the merge isn't possible → `failed` with the PR link); if the base advanced repeat rebase
  + push; then `git push origin --delete task/<id>` (ignore the error if already deleted). Don't check
  out other branches: the worktree stays on `task/<id>`.
- **pr, in place**: verify the checkout is clean for the files you'll touch; `git fetch origin`; `git
  switch -c task/<id> origin/<base>` (or `<base>` without a remote); work; same PR steps; at the end
  `git switch <base> && git pull --ff-only` and `git branch -D task/<id>`.
- **local_merge, parallel**: commit; `git rebase <base>`; repeat verification; `git -C <repoDir>
  merge --ff-only task/<id>`; if it fails because `<base>` advanced, rebase and retry; if the main
  checkout has modifications that prevent it → `failed`.
- **local_merge, in place**: `git switch -c task/<id> <base>`; work; commit; `git switch <base>`;
  `git merge --ff-only task/<id>` (if not a fast-forward: `git rebase <base> task/<id>` and retry);
  `git branch -d task/<id>`.
- **push**: commit on the current branch; `git pull --rebase`; repeat verification if it brought
  changes; `git push`.
- **commit**: commit on the current branch. No push.

**Reviewer instructions.** For `review` tasks `get_task` returns neither the worker instructions nor
`delivery` (no delivery steps: the reviewer doesn't commit, push, or merge): it returns the
instructions of `src-tauri/src/board/prompts/reviewer_instructions.md` (included with `include_str!`,
in English), followed by the engineering standard with which it judges the diff (the sentence
`REVIEWER_STANDARD_INTRO` and the numbered rules, without the worker preamble; see "Engineering
standard"), plus the normal `environment` and the workspace rules appended as usual. See "Review
tasks".

**Planner instructions.** For `plan` tasks `get_task` returns neither `delivery` nor the engineering
standard: it returns the instructions of `src-tauri/src/board/prompts/planner_instructions.md`
(English, derived from the Task Intake skill), its own `environment` (`planner_environment`: without
delivery mode, with the read-only worktree), and the workspace rules. See "Planning tasks" (and
"Planning in a folder without git" for the extra section of `planner_root.md`).

**E2E-flagged tasks** (`e2e: true`, `work`). The text changes only for them; for the others it's
identical to before. The `E2E_STEP` step (`board/texts.rs`) says to call `run_e2e`, then
`get_e2e_result` with `wait_seconds: 25` until the state is no longer `running`, that only the app's
run counts (running the command by hand doesn't), and to continue only with `passed` (otherwise fix,
commit, repeat verification and step, or `complete_task failed`). Step position:

- `pr` (parallel and in place): after the rebase onto `origin/<base>` and before `git push`.
- `local_merge` parallel: after `git rebase <base>`, before `merge --ff-only`.
- `local_merge` in place: after committing the work, before `git switch <base>`.
- `push`: after `git pull --rebase` (and repeating verification), before `git push`.
- `commit`: after the commit, last step.

Before the final `complete_task` call is the `E2E_GATE` line: `completed` is accepted only if the
last run passed on the current code (same tree and same uncommitted changes); after a later rebase,
merge, or commit the step must be redone; `failed` is always accepted. In `environment` a line `- E2E
tests: required for this task...` reports command, JUnit report, and timeout (only if the repository
still has the configuration).

On retry of a failed task `get_task` adds `previous_attempt` (report summary and note), so the worker
restarts from where it stopped (same branch/worktree).

**Engineering standard.** Every worker receives, after the common instructions and before the
workspace rules, the standard `WORKER_GUARDRAILS` (`board/texts/standard.rs`, in English): the
worker-facing preamble of `src-tauri/src/board/prompts/worker_standard_preamble.md`, a blank line,
and the numbered rules of `src-tauri/src/board/prompts/engineering_standard.md` (both included with
`include_str!`). The rules are **a single source** with two variants: in the file the text that
applies only to queued tasks sits between `<queue>` and `</queue>`, what applies only to an
interactive tab between `<interactive>` and `</interactive>`, the rest applies to both; the markers
never reach the model, a rule that's left empty disappears, and the rules renumber. The queued-task
variant (`ENGINEERING_STANDARD`, 13 rules) is received by the worker and the reviewer, introduced to
the latter by its own sentence (the reviewed tasks' workers had to follow the standard, the diff is
judged on it; the rules about delivery, `follow_ups`, report, or `failed` describe worker duties to
check, not to perform). The **interactive variant** (`INTERACTIVE_STANDARD`, same preamble, 12 rules)
is for Bots with `work` launched in a tab: no rule about the spec's E2E scenarios, extraneous problems
are reported to the user instead of in `follow_ups`, self-review precedes the end of work instead of
delivery, and if verification doesn't pass, the user is told what fails instead of closing the task
as `failed`; it never cites `complete_task`, `follow_ups`, or delivery. The app writes it
(`bots/engineering_standard.rs`, atomic write, only if changed) to `<data folder>/bot-instructions/
engineering-standard.md` at every startup and restore of a Bot tab, and delivery as
`InteractiveRequest::instructions_file` in the target's path format (Windows or `/mnt/...` for WSL,
refused if it isn't safe among double quotes in shells): Claude Code adds it to the system prompt
with `--append-system-prompt-file "<file>"` (also in `restore_command`), OpenCode with the
`instructions` key of `OPENCODE_CONFIG_CONTENT` (also in `restore_env`). An agent that doesn't declare
`applies_instructions` starts the Bot anyway, without the standard and with the warning `<agent> does
not support system instructions: the engineering standard is not applied`; a file that couldn't be
written gives the warning `the engineering standard could not be prepared (...): not applied` (on
restore, an Italian warning). A tab saved before this version doesn't have the flag in Claude Code's
restore command: it restarts without the standard until the Bot is reopened. The rules: respect for
the project and the framework's patterns, SOLID and clean code, no "god" files, security as blocking
(not a follow-up), performance by design, errors and edge cases, **concurrency** (only if the change
touches shared state, files, locks, threads, or async tasks: no races or deadlocks, no I/O under lock,
atomic writes with a temp file and rename, idempotent retried operations), **useful tests** as part of
the change (they fail if the behaviour breaks, assert observable outcomes, deterministic and
independent), **E2E scenarios** (if the spec has an E2E scenarios section every scenario becomes a
test of the project's E2E suite, with user-facing locators, observable outcomes, no fixed waits, and
independent tests; the suite runs before delivery), **UI** (only if the change touches an interface:
keyboard and accessible name for every interactive element, visible focus handled in dialogs, texts
translated with the project's mechanism, loading, error, and empty states), **documentation aligned**
in the same change (comments explain the why), strictness on scope, and **harsh self-review** of one's
diff before delivering, with an **honest report**: what was verified and how, what wasn't and why,
never a check declared passed if it wasn't run on the final code. The workspace rules add project
specifics and never loosen the security rules.

## Scheduler

In per-project mode (the default), each changed board runs the pure scheduler. Standby tasks are never candidates.

1. Nothing if the board is `paused`, if the workspace is archived, or if it uses windows
   (`use_schedule`) and the window is closed.
2. Candidates: `queued` with all dependencies `done`, in array order. A task whose agent isn't ready
   in the workspace target (not found, package missing or old, integration disabled) isn't a candidate
   and takes no slot: it doesn't fail, stays `queued`, and starts on its own as soon as the agent is
   `Ready`. The view exposes `agent_unavailable: { agent, reason }` (reason = `not-found`,
   `not-installed`, `outdated`, `disabled`; absent if the agent is ready or readiness is still being
   checked). Readiness is the last note (renewed every 15 s in the background, never under the
   registry lock) and is re-evaluated at every timer round and every change; `get_workspace_settings`
   reports it per agent in `agents[].readiness`.
3. Slots: two tasks of the same folder without git (`no_git`, see "Folders without git") never run
   together, even in parallel mode. In parallel mode (`pr`/`local_merge` with `parallel`) up to
   `max_parallel` running in the board; otherwise **1 running per repository** (key `repo`), in any
   case within `max_parallel`. A `plan` task, which always runs in its worktree, doesn't occupy the
   repository.
4. Each chosen one moves to `running` (`worker_status = starting`, `attempts += 1`, `started_at`); the
   real start (git + spawn) runs outside the lock on a separate thread.

**Worker start and agent.** The worker command is built by the task's agent's
`WorkerAutomation::command` and returns an `AutomationLaunch { command, env }`: the command is typed
into the tab, the `env` variables are set by the backend on the tab's process before the shell starts
(for Claude Code there are none; OpenCode passes model, starting agent, and permission rules through
it, with `provider/model` models). The model is the task's, then the workspace's for the agent, then
the agent's default, and is always validated by the task's agent.

No `plan_completed` event: the UI shows the state.

### Global queue

Settings → App → Hours selects `queue_mode` and `global_max_parallel` (1–16, default 1).
In global mode, `board::schedule_global` runs across all boards after changes. It chooses ready
queued tasks by rank, skipping archived, paused or unavailable projects, closed time windows,
busy repositories, occupied no-git folders, unavailable agents and boards at capacity. Dependencies
remain local. Running tasks count toward both limits and continue across mode or limit changes.
Changing the settings triggers a fresh scheduling pass.

- `TaskRef` pairs workspace and task IDs. `board::waiting_queue` sorts queued and standby tasks
  by rank, breaking ties by board and array order. Ranks are maintained in both modes.
  `Registry::rank_dirty` appends new, retried and released tasks with a step of 1024.
  `board::place` uses gaps between ranks and renumbers when there is no space left.
- Home shows the global queue and each task's workspace and waiting reason. Drag, use Move to top,
  or press Alt+↑/↓. Project moves update global rank and global moves update the project array
  through `Board::follow_rank`. Review fixes precede the first queued task in their project.
- Standby tasks remain visible but cannot move. The workspace queue groups them below upcoming
  tasks. Kanban puts them at the bottom of To do. Home and the current activity bar count them
  separately. A held task requires no attention. Its dependents show what they are waiting for.
- Only users may hold and release tasks. MCP tools stay workspace-scoped. `list_tasks` includes
  standby in status filters and counts. Editing or deleting a held task follows queued task rules.

## Lifecycle

```text
queued --scheduler--> running --complete_task completed--> done (worktree cleanup)
                         |--complete_task failed----------> failed
                         |--tab closed / agent exited without a report--> failed (note)
                         |--start failed (git, setup, precondition)--> failed (note)
                         \--user: Stop--> failed (note "stopped by the user", tab closed)
                         \--workspace archived--> queued (note "interrupted: the workspace was archived";
                                                    workers detach, E2E runs are cancelled)
failed (session-end, tab open) --the same worker's complete_task--> done | failed (note "reopened: ...")
failed --user: Retry on standby--> standby
queued --user: Hold--> standby (in place)
proposal --user: Accept on standby--> standby (all or selected tasks)
standby --user: Release--> queued (at the end)
failed --user: Retry--> queued (at the bottom of the queue; worktree and branch are reused)
queued|standby|failed --user/Intake: Delete--> removed (only without non-done dependents)
queued|standby|failed --user: Delete all--> removed together with the non-done dependents, direct and indirect
                                         (all or nothing: if one is running, error and nothing changes)
```

A review (`kind: "review"`) follows the same lifecycle: `complete_task completed` always takes it to
`done`, **even with `verdict: "issues"`** (the verdict is in the report); a `failed` review stays
`failed`. A planning task (`kind: "plan"`) follows the same lifecycle: `completed` (with the proposal
or with the questions for the user in the `summary`) → `done`, without delivery or diffstat.

**E2E in the lifecycle.** `complete_task completed` of a `work` task with `e2e: true` goes through the
block (see "E2E tests", The block): if refused the task stays `running`, with no other effects. When
the task leaves `running` (completed, failed, stopped, tab closed) the app emits the `Effect::CancelE2e
{ ws_id, task_id }`, applied outside the lock, which cancels its running runs; archiving or removing
the workspace cancels the whole workspace's.

- On app restart the `running` ones become `failed` (`interrupted: the app was restarted`): see "Files
  on disk: schema, migration, and recovery".
- `session-end` counts only if it comes from the agent session bound to the worker (events from
  secondary processes, or without an id after the binding, ignored with a trace in the note; without a
  binding an event without an id counts as before). If the task fails anyway while the worker's tab is
  open, that worker's `complete_task` reopens it and concludes it with the report, provided no retry
  has taken it over (details in DESIGN.MD, `automation/`).
- Worker Stop hook: if it ends the turn without `complete_task` and without background work, the first
  time the app answers with a block and the reminder (English): "If the task is done, deliver it and
  call complete_task. If you are waiting for the user's decision, end your turn again: the user will
  answer here." The second time the worker becomes `idle` → `attention`. `needs_input` (permission
  waiting) → `attention`.
- Question to the user: the worker calls `ask_user`, which records the question on the task and
  returns immediately; the worker ends its turn. On the Stop hook with a pending question the app does
  **not block** the turn (no reminder) and the worker moves to `awaiting_answer` (not `attention`:
  it's a question, not a permission). The user answers in the worker's session: when Enter is pressed
  in the terminal while the worker is `awaiting_answer`, `pty_write` closes the question (`answered_at`
  without `answer`) and resumes the worker. A permission requested during the question takes the
  worker to `needs_input` → `attention`: there Enter approves the permission and doesn't close the
  question. It can also be answered from the worker's chat, from the chat that proposed the task, from
  "Waiting for you", and from Telegram (see "Answering a question").
- System notifications (in Italian): a reviewer that queues fixes (`kind: "fixes"`, see "Review
  tasks"); when a task enters `attention` ("<title> needs attention"), in `failed` ("<title> failed"),
  or its worker starts waiting for an answer ("<title> has a question"). No notification for `done`.

## Session authentication and roles

MCP tool calls and hook events arrive from child processes of a terminal, on the same local socket
(`127.0.0.1`). So a process can't impersonate another session, every terminal has a **secret of its
own**:

- **Issue.** At terminal open (`pty_spawn`) `AutomationState::issue_credential` generates 32 bytes
  from the system random generator (`getrandom`), 64 hex characters, bound to the tab id. The secret
  reaches the shell in `CLI_COMPANION_TOKEN` (on WSL also in `WSLENV`, with `/u`) together with
  `CLI_COMPANION_SESSION` (the tab id) and `CLI_COMPANION_PORT`. Reopening a tab with the same id
  replaces the secret: the old one is no longer valid.
- **Verify.** `--notify` and the MCP server send it back in the JSON line (`token`, `session`). A hook
  event without a valid `tab_id` and without the secret **of that tab** is dropped by the `ipc` gate
  (it reaches neither the core nor the frontend, and the secret never leaves the backend). An RPC
  (`{"rpc":1,"token","session","method","params"}`) goes through `automation::auth::authenticate`:
  protocol version, valid tab id, equal secret (constant-time comparison). Invalid id, unknown
  session, and wrong secret give **the same error** (`invalid session credentials`): no oracle for
  whoever tries to guess.
- **Revoke.** The credential lives as long as the shell's output stream: when the shell exits or the
  terminal closes, it's revoked (on the late close of an old credential, the one of the tab reopened
  with the same id stays valid). The secret never appears in logs or in a `Debug`.
- **Self-test.** "Test notification" (`test_agent_notify`) uses a throwaway probe credential
  (`probe-<random>`), not a terminal's.

The caller's **role** is decided by the app, not the caller: it comes from the tab
(`Role::of_worker`). The worker of a `work` task is `worker`, of a `review` task `reviewer`, of a
`plan` task `planner`, every other cli-companion tab (Intake included) is `session`. The assistant's
process, which has no tab, has a credential of its own with the role `assistant`
(`AutomationState::issue_assistant_credential`): it isn't tied to a workspace, and it can call only its
own tools, which no other role can call. The single table
of methods allowed to each role is `Method::roles` in `automation/roles.rs` (an exhaustive `match`:
adding a method forces you to decide who calls it); `rpc::dispatch` uses it for access control and the
MCP server to choose the tools, and a test verifies they match. A disallowed method answers
"`<method>` is reserved for automated sessions" (to a session) or "`<method>` is not available to
automated sessions" (to a worker); an archived workspace's tab answers "workspace is archived" to
everything.

| Method | `worker` | `reviewer` | `planner` | `session` |
|---|:-:|:-:|:-:|:-:|
| `whoami` (MCP server handshake, not a tool) | yes | yes | yes | yes |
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

The role `assistant` has only `whoami` and the 16 tools of `mcp/tools/assistant.rs`, all reserved for it:
see "`assistant/`" in [DESIGN.MD](DESIGN.MD).

The Project tools, and the tasks' `goal` field in `propose_tasks` and `update_task`, exist only with
the Project enabled in the tab's workspace (`Gate::Project`): when off, the list and schemas are as
always and a call answers "the Project is disabled for this workspace: the user can enable it in the
workspace settings". Contract in [PROJECT.MD](PROJECT.MD), "MCP tools" and "Tasks' goal".

`ask_user` is always available to worker and planner: the question stays on the task and the user
answers in the worker's session. Until 0.31 it depended on the Agents HUB (`Gate::Hub`); in 0.32 the
switch was removed with the HUB (see [design/piano-ui-essenziale.html](design/piano-ui-essenziale.html)).
The reviewer doesn't have it on purpose: its verification must not stop on an answer, and it puts
doubts in the verdict.

## MCP tools

The MCP server chooses the role with the internal `whoami` RPC (not a tool) and exposes different
tools based on the tab: **worker** (`role: "worker"`, tab registered as a `work` task's worker),
**reviewer** (`role: "reviewer"`, worker of a `review` task), **planner** (`role: "planner"`, worker
of a `plan` task), **assistant** (`role: "assistant"`, the process of the app's assistant), or
**session** (`role: "session"`, any other cli-companion tab: Intake or a normal terminal). Outside cli-companion, no tool. If the app doesn't answer `whoami` within 3 s the handshake
doesn't block: the list is empty, the server retries in the background and, as soon as it receives the
role, notifies the client (`notifications/tools/list_changed`) and the tools appear. Descriptions and
errors in English. The MCP server's instructions (English) say: you may propose tasks for this
workspace's queue with propose_tasks and read and propose changes to the workspace settings with
get_workspace_settings and propose_settings; the user approves them in the app; never wait for
workers.

Worker:
- `get_task` → `{ task, title, instructions, environment, delivery, dependencies?, previous_attempt?,
  skill?, goal? }`. `goal` (only with the Project on and a task with `goal`): the goal, its milestone,
  and the decisions in force (see [PROJECT.MD](PROJECT.MD), "The `goal` block of `get_task`").
  `dependencies` (omitted if empty): for each direct dependency `done`, the same form and the same
  limits as `reviewed_tasks`. If present, the common instructions gain the line "Read `dependencies`
  before starting..." (the dependencies are delivered and already in the base); otherwise nothing
  changes. If the task has a skill (Bot snapshot), `skill` is the name to load with the agent's skill
  tool and `instructions` starts with "Before starting, load the skill <skill> with your skill tool;
  the instructions of this task take precedence over the skill where they conflict." (same for
  `review` and `plan` tasks). Without a skill the output doesn't change. If the task's agent declares
  the `ExplorationDelegation` contract (today only Claude Code) and the task belongs to a Bot that
  explores code (`review`; `plan` without skill or with `code-research`; `work` without skill or with
  `bug-fix` or `safe-refactor`: Reviewer, Planner, Researcher, General, Bug Fixer, Refactorer), at the
  end of `instructions` there's the "Exploration delegation" paragraph
  (`board/prompts/exploration_delegation.md`, `automation/exploration.rs`): it says to entrust the
  broad read-only passes to the `cli-companion-notify:explorer` sub-agent (Haiku, `Read`/`Grep`/`Glob`,
  shipped in the plugin) and never to delegate the task's judgement. The other Bots and the user skills
  don't receive it.
- `complete_task { status: "completed" | "failed", summary, commit?, pr_url?, files_changed?, tests?,
  follow_ups? }` — `blocked` accepted as a synonym of `failed`. For tasks with a worktree the app
  computes the diffstat. The tab closes after ~1.5 s. `verdict` and `findings` are an error on a `work`
  task. For an E2E-flagged task `completed` is subject to the block (see "E2E tests"); the report
  receives the last run in `e2e`. With the Project on the outcome also reaches the project (goal
  completion, `follow_ups` in the inbox): see [PROJECT.MD](PROJECT.MD), "The task flow".
- `run_e2e {}` → `{ run_id, status: "running" }`. Returns immediately: the app launches the task
  repository's E2E in the worker's folder (see "E2E tests"). Errors (English): repository without E2E
  configuration ("E2E tests are not configured for repository '<repo>': ask the user to configure them
  in the repository settings"); a run already in progress in the folder ("an E2E run is already in
  progress in this folder (run_id ...): wait for it with get_e2e_result"); no free port; task no longer
  assigned to the session.
- `get_e2e_result { run_id?, wait_seconds? }` → the `E2eRun` of the task's last run (form in "Data
  model"). With a `run_id` different from the last: error `unknown run_id: the last E2E run of this
  task is <id>`; without runs: "no E2E run for this task: call run_e2e first". `wait_seconds` integer
  0..=25 (default 0): if the run is `running` it waits up to that time for it to finish (wait outside
  locks). The 25 s cap keeps every RPC under the MCP server's 30 s `RPC_TIMEOUT`; the caller repeats
  until the state is no longer `running`. Out-of-range value: "wait_seconds must be an integer from 0
  to 25".

Reviewer (worker of a `review` task; never `update_task`, `delete_task`, `propose_settings`, or skill
tools; all the other session methods remain forbidden):
- `get_task` → `{ task, title, instructions, environment, reviewed_tasks, previous_attempt? }`.
  `instructions` are the reviewer's, **without `delivery`**. `reviewed_tasks` has, for each direct
  dependency, `{ id, title, status, summary (truncated), commit, pr_url, files_changed, diffstat,
  tests, follow_ups, truncated? }` (lists and texts limited; `truncated: true` if something was cut).
  It doesn't include the spec: the reviewer reads it with `get_task_details`. The reviewer doesn't
  receive `dependencies` (the reviewed tasks' reports are already in `reviewed_tasks`) and its
  instructions don't have the "Read `dependencies` before starting..." line.
- `complete_task { status, summary, verdict?, findings?, ... }` (as above, plus the verdict fields):
  with `status: "completed"` `verdict: "passed" | "issues"` is required; `findings: string[]` (same
  limits as `follow_ups`: max 100 entries, 1..=2000 characters) is required and non-empty with
  `issues`, allowed as suggestions with `passed`. With `status: "failed"` `verdict` is an error
  (`findings` allowed).
- `get_task_details { id }`: as for the session, but the RPC allows it only to `review` tasks'
  workers. Normal workers see nothing new.
- `list_tasks { status? }`: compact rows `{ id, title, status, kind?, waiting_on?, origin? }` in queue
  order (the reviewer needs the order and the waits to choose `blocks`).
- `propose_tasks { tasks, blocks? }`: same validation as the session (plus `blocks`: ids of queued
  tasks to make wait), but **without a pending proposal**: it returns `{ status: "accepted", tasks,
  waiting, message }` and the fixes are already in the queue (see "Review tasks", "Problems"). The RPC
  allows it only to `review` tasks' workers.
- `get_workspace_settings {}`: read-only, in the task's workspace (as for the planner, with the
  description not citing `propose_settings`): the reviewer chooses the Bot from `bots` and the
  optional `model` of the fix tasks and the new review from `agents[].models`.
- `run_e2e` and `get_e2e_result`: the same as the worker, on the reviewer's folder and task (the run
  is in the review's `Task.e2e_run`; there's no block: the verdict is the reviewer's).

MCP server instructions for the reviewer (English): automated reviewer; call get_task first; verify
the integrated result without changing files; propose fixes with propose_tasks; always finish with
complete_task and a verdict.

`whoami` also answers `project: true` to a session whose workspace has the Project enabled; the MCP
server reads it once with the role (absent = off). The worker and planner instructions say to call
`ask_user` for a blocking doubt, instead of asking in words.

`ask_user { question, options? }` (worker and planner; listed right after `complete_task`): asks the
user a blocking question.
- `question`: string 1..=2000 characters; `options`: at most 5 strings of 1..=80 characters, on one
  line, unique. The tool schema uses the constants of `board/question.rs`.
- Answer: `{ question_id, message: "Question sent to the user. End your turn now: the answer will
  arrive as the user's next message in this terminal." }`. Returns immediately: the worker ends its
  turn and the answer arrives to it in the terminal.
- Errors (English): another question waiting ("a question is already waiting for the user's answer:
  end your turn now, the answer will arrive in this terminal"); invalid parameters (empty or too-long
  text, too many options, empty option, on multiple lines, duplicate or too long).

### Answering a question

The user answers in the worker's session, like any other agent message. Enter in the terminal closes
the question (`answered_at` without `answer`) and the worker returns to `running` (see "Question to
the user" in the lifecycle).

The app also takes the answer on a form with the suggested options and a free text
(`components/questions/WorkerQuestionForm.tsx`): above the composer of the worker's chat, above the composer of
the chat that proposed the task, and on the item of "Waiting for you". All three call `task_answer` and share
the draft; Telegram has its own buttons. All of them take the same road
(`automation/answer.rs`): the answer is written into the worker's terminal and then submitted, and the submit
closes the question like the user's Enter. The board update then removes the question everywhere, so a second
answer from another place is refused (`AnswerError::Closed`).
- The chat that proposed the task (Intake, for example) shows the questions of the tasks accepted from its own
  proposals (`proposedQuestions` in `lib/chatProposals.ts`): the record in `proposal_history` is an accepted task
  proposal of that tab, and the task has its id and was created at `decided_at`, since ids can be reused. Tasks
  created by hand or proposed by another session, a reviewer's fixes included, don't appear there. These
  questions don't block that chat's composer; the worker's own chat still waits for the answer.
- The text is stripped of control characters (at most 8,000 characters) and pasted as one block, so an
  answer on several lines arrives as a single message.
- It is delivered only if that question is still open in that session and the worker is
  `awaiting_answer`. The check is repeated before the submit, and both writes happen under the registry
  lock that a permission hook also needs before the agent can show its dialog: the text can't end up in
  a permission dialog and approve it.
- If the worker isn't waiting yet (its turn is still ending, or it asks for a permission) nothing is
  written and the user is asked to try again. If something changed between paste and submit, the text
  stays in the terminal, unsent, and the user is sent to the PC.

### Deciding from Telegram

`automation/remote.rs` exposes the other decisions taken outside the window: proposals
(`boards::proposal_decide_selected`, always on the whole proposal), settings proposals
(`settings::settings_proposal_decide`; the ones with sensitive fields can only be discarded), `retry` and
`stop` (`boards::task_action`), pause and resume (`boards::board_set`). They are the functions behind the
Tauri commands, with the same validation and revisions. What Telegram offers, and when, is in DESIGN.MD,
"`telegram/`".

Planner (worker of a `plan` task; tools in `mcp/tools/planner.rs`; never `update_task`, `delete_task`,
E2E, `propose_settings`, or skill tools):
- `get_task` → `{ task, title, instructions, environment, previous_attempt? }`, **without `delivery`**
  (see "Planner instructions").
- `complete_task { status, summary }`: with `status: "completed"` `commit` and `pr_url` are an error
  ("commit and pr_url are not accepted for plan tasks: a plan delivers no code"), `verdict` and
  `findings` always are ("only accepted for review tasks"); `failed` as for every worker. No diffstat.
  The tool exposes only `status` and `summary`.
- `propose_tasks`: as for the session, with `source_task` = the id of the `plan` task. **A single**
  proposal registered per worker: the second answers "this plan task already made its proposal: a
  planner calls propose_tasks once. Call complete_task now." (a call refused by validation doesn't
  count).
- `list_tasks`, `get_task_details`, `get_workspace_settings`: as for the session, in the task's
  workspace (the description of `get_workspace_settings` doesn't cite `propose_settings`).

MCP server instructions for the planner (English): automated planner; call get_task first; explore
without changing anything; a single propose_tasks call or the questions in the summary; always finish
with complete_task; nobody reads the terminal.

Session (workspace = the tab's):
- `propose_tasks { tasks: TaskSpec[] }` — `TaskSpec = { id, title, task, bot, model?, agent?,
  depends_on?, repo?, kind?, goal? }` (`goal`, only with the Project on: an open goal, see
  [PROJECT.MD](PROJECT.MD), "Tasks' goal"; `bot` required in proposals: id of a Bot from
  `get_workspace_settings.bots` whose `kinds` include the spec's `kind` (`general` only for work,
  never for a review), otherwise "tasks[<i>]: task <id>: bot is required (see
  get_workspace_settings.bots)"; `model` is an optional override of the Bot's model; `kind` `work` |
  `review`, default `work`; a `review` requires at least one dependency, checked at proposal,
  acceptance, manual creation, and edit: "task '<id>': a review task needs at least one dependency
  (depends_on: the tasks it reviews)"). `kind: "plan"` is refused here as in `update_task`,
  `task_create`, and `task_update` (`kind "plan" is reserved to the app: …`), and a `plan` task doesn't
  change kind ("the kind of a plan task cannot be changed"). `e2e` (bool, default `false`) requires the
  task's repository to have `e2e` configured, checked at the same four points: "task '<id>': e2e
  requires an E2E command configured for repository '<repo>'". It validates everything (ids unique
  also against existing tasks and the other proposals, dependencies toward the proposal itself or
  existing tasks, no cycles, `repo` existing and git if the mode uses branches). It creates a pending
  **proposal** and returns `{ proposal, status: "pending" }`: "the user will accept or discard it in
  the app". It doesn't wait for the decision. With a Bot the task uses the Bot's agent, model, effort,
  and skill: `model` (a name from the Bot agent's catalogue) overrides it, `agent` is optional and must
  match the Bot's, otherwise "task '<id>': agent <a> does not match the agent of bot <bot> (<agent>):
  omit agent or choose another bot". Bot errors: "task '<id>': unknown bot: <id> (see
  get_workspace_settings.bots)", "task '<id>': <name> is disabled: enable it in the bots settings",
  unusable agent (as below), "bot <bot> needs the skill <skill>, which <agent> cannot load: choose
  another bot". Without a Bot (old tasks, created by the user) `agent` (an agent id, from
  `get_workspace_settings.agents`) is the agent running the task and `model` is a name from its
  catalogue; absent = the workspace's (then the global default). The same check applies at proposal,
  acceptance, manual creation, and edit: "task '<id>': unknown agent: <id>" (or "<name> is
  disabled…", "<name> does not support automated sessions", "invalid model for <name>: <model>").
  The proposal keeps the spec as written; **at acceptance** the Bot is resolved and agent, model,
  effort, and skill are **copied into the task** (snapshot, with the Bot id for the UI): modifying or
  deleting the Bot afterwards doesn't change already-queued tasks.
- `list_tasks { status?: string[] }` → compact rows `{ id, title, status, kind? (`review` and `plan`),
  e2e? (only `true`), verdict? (if the report has one), attention?, waiting_on?, blocked_by? (ids of
  the `failed` ones a `queued` or `standby` task depends on), fail_reason? (only if `failed` and known),
  agent_unavailable? (`{ agent, reason }`, see "A task's agent and model"), summary? (300), note?
  (200) }` + `counts` + `proposals_pending`.
- `get_task_details { id }` → full task (text, report, worktree, `agent`, `model`) with its view
  (`agent_unavailable` included).
- `update_task { id, title?, task?, depends_on?, repo?, bot?, agent?, model?, kind?, e2e?, goal? }` —
  only `queued`, `standby` or `failed`; `repo` only without a worktree. Returns the task without text. The agent
  is rechecked only if the patch contains `agent`, `model`, or `bot` (`agent: null` = the workspace's
  or the global default, resolved now). If the task has a Bot, `agent` and `model` are cleared unless
  the patch contains them, and the Bot is resolved again (new snapshot); `bot: null` returns to the
  behaviour without a Bot and clears effort and skill. A patch without these keys leaves the snapshot
  as is; with `kind` the task's Bot must be able to run the new kind (see "Bot task kinds"). The title
  of a task whose agent was disabled is modified anyway.
- `delete_task { id }` — only `queued`/`standby`/`failed` and without non-`done` dependents.
- `get_proposal { id }` → the pending proposal with the full specs (`tasks`, `source_task`);
  `update_proposal { id, tasks }` replaces the tasks of a pending proposal (same schema and checks as
  `propose_tasks`, with the ids of the *other* pending proposals reserved; all or nothing, ids and
  origin stay, returns `{ proposal, status: "pending", tasks }`); `discard_proposal { id }` discards it
  (same path as the user's discard: the board is published and saved). There's no accept tool: that
  remains the user's.
- `get_workspace_settings {}` → `{ settings, agents, bots, repos, allowed, limits,
  pending_settings_proposals }`: `bots` lists **all** the Bots (enabled or not), in list order, each
  with `{ id, name, task, enabled, agent, agent_error, readiness, model, model_choice, effort, skill,
  kinds }`: `task` is what the Bot is for (English), `kinds` the task kinds it can run (`[]` =
  interactive only), `agent` the agent resolved in the workspace (`null` if unresolvable, with
  `agent_error`), `readiness` that agent's readiness in the workspace (`ready` = usable), `model` the
  concrete resolved model (`null` = the CLI default). The settings `propose_settings` can change
  (`settings`, with `agent` and `worker_agents`), the repositories with their configuration (`null` =
  none), the allowed values, the limits (`limits.agents_per_proposal`), and the pending settings
  proposals. `agents` lists the **enabled** agents, in registry order, each with `{ id, name,
  is_default, models: [{ id, label, tier }], default_model, rule_format: { max_rules, max_rule_chars,
  example } | null, readiness }`: `tier` is `standard` (well-defined work) or `strong` (design, risk,
  hard bugs); `default_model` is `null` if the agent decides; `rule_format` is the shape of
  *that* agent's `allow`/`deny` rules (`null` = no rules apply); `readiness` (`ready`, `not-found`,
  `not-installed`, `outdated`, `disabled`) is probed at the moment in the workspace target, so the
  call can take a moment. It's the source from which Intake and Project Setup derive agents, models,
  and rule syntax: no skill names an agent or a model.
- `propose_settings { reason, worker_rules?, agent?, worker_permission?, worker_agents?, delivery?,
  use_schedule?, default_launch?, launches?, repos? }` — only the passed fields change; lists and
  `worker_rules` replace the current ones. `agent` (string or `null`) is the workspace's worker
  agent: `null` = the global default, otherwise a registered, enabled integration with automation
  (same errors as `propose_tasks`). `worker_agents` has an agent id as key (registered, even if
  disabled: its settings are preserved; at most `limits.agents_per_proposal` per proposal) and as
  value `{ model?, allow?, deny? }`, at least one field: `model` is a name valid for that agent
  (`null` = its default), `allow` and `deny` replace the lists and respect the agent's `rule_format`;
  an entry left empty is removed. `delivery` also accepts only some of its fields (`mode`, `parallel`,
  `merge_method`); `repos` has the repository folder as key (`.` = root) and as value `{ base_branch?,
  container_root?, copy_ignored?, setup?, cleanup?, remove_force?, e2e? }` (`e2e`: `{ command, junit,
  timeout_min? }` in place of the current, `null` removes it) or `null` to remove its configuration.
  All-or-nothing validation; returns `{ proposal, status: "pending" }` and doesn't wait for the
  decision (see "Settings proposals").
- `save_skill`, `list_skills`, `delete_skill` — the user's global skills (`skill-wizard` skill,
  `skill-wizard` Bot); they don't belong to a workspace and are forbidden to workers (see "Session
  authentication and roles").

## E2E tests

The E2E tests are an explicit, optional activation in three parts: repository configuration, task
flag, execution and delivery block handled by the app (`automation/e2e.rs` and `automation/e2e/`, pure
part in `board/e2e.rs`).

### Configuration and flag

- **Repository configuration** (`RepoConfig.e2e`, `workspaces/e2e.rs`, optional, omitted if absent):
  `{ command, junit, timeout_min }`. `command`: one line, non-empty, max 2000 characters. `junit`:
  path relative to the task folder, `/` as separator, no `..`, max 300 characters. `timeout_min`: from
  1 to 60, default 20 (old files without the field are read). Validated by `RepoConfig::normalized`,
  hence also by `set_repo_config` and `propose_settings`; `get_workspace_settings` returns it with the
  rest of the configuration.
- **Task flag** (`Task.e2e` / `TaskSpec.e2e`, bool, default `false`, omitted from the JSON if `false`):
  "this task must pass the E2E tests". Allowed only if the task's repository has `e2e` configured
  (`check_e2e_configured`, `automation/worktrees.rs`), checked at proposal, acceptance, manual
  creation, and edit. Visible in `list_tasks` (only if `true`) and in `get_task_details`. An `e2e` task
  in a folder without git is refused at proposal, acceptance, creation, and edit, and fails at start if
  the folder is no longer git ("task '<id>': e2e needs a git repository: <folder> is not one …"): the
  delivery block compares a git fingerprint of the code (see "The delivery block"). Manual runs
  (`run_e2e`, the button) remain possible. See "Folders without git".

### Execution

The command is launched by the app, not the worker's shell: only the app's outcome counts. `run_e2e`
(worker and reviewer; normal sessions don't have these tools) or the manual run (below) start a
background job on a host thread (`Host::defer`), never under the registry lock: the call returns the
`running` state immediately.

- **Where**: in the task's folder (worktree or checkout, in the workspace format: Windows or WSL); for
  the manual run, the repository folder. One run at a time per folder (also across tasks and manual);
  another request receives the "already in progress" error with the active `run_id`.
- **Timeout**: `timeout_min` (then `error`, `timed out after N s`).
- **Environment**: the repository hook variables (`REPO`, `WORKTREE`, `TASK_ID`, `BRANCH`, `BASE`,
  `CONTAINER_WORKTREE`) plus `CLI_COMPANION_E2E_PORT`: a free local TCP port reserved for the run
  (never the same for two runs in progress, released at the end). It's a contract with the projects
  that use it (the name doesn't change): the command uses it for the app server under test. With WSL2
  the port's freedom is verified on the Windows side; the service in the distro reopens it by itself.
- **Old report**: before starting the app deletes the configured JUnit file (if it can't: `error`
  "could not delete the old JUnit report"), so a previous run's report can't be mistaken for the new
  one.
- **Code fingerprint** (`code`), computed at the start: `commit` (HEAD), `tree` (HEAD's tree), and
  `changes` (a 64-bit FNV-1a hash, 16 hex digits, of the output of `git status --porcelain
  --untracked-files=no`: uncommitted modifications of tracked files). Absent if git fails.
- **Output**: only the last 64 KiB per stream (stdout, stderr) of the command are kept; in
  `output_tail` go the last 4000 characters. The error text is limited to 1000.

**Verdict** (decided by the app, without models):

| Situation | State |
|---|---|
| exit 0, JUnit present with at least 1 test and no failure/error | `passed` |
| JUnit with at least one failure/error (any exit) | `failed` |
| exit != 0 with a clean report | `failed` (`error`: "the command exited with an error although the report has no failures") |
| command didn't start, timed out, or was cancelled | `error` |
| JUnit missing, unreadable (over 16 MiB, not UTF-8), invalid XML, or without tests | `error` |

**JUnit parser** (`automation/e2e/junit.rs`, quick-xml, external entities never expanded): tolerant on
content (Playwright, Vitest, pytest, Surefire), strict on form (malformed XML or a root other than
`testsuites`/`testsuite` = error). It counts per `testcase`: failed if it has `failure` or `error`,
`skipped` if it has `skipped`; nested `testsuite`s are counted once. The `failures`/`errors`
attributes of `testsuites`/`testsuite` aren't lost: failures are the max between the testcase count
and the attribute count. `flaky` only exists if the report exposes new retries (testcases passed after
a retry). `failed_tests` reports the first 20 failures in report order; `file` comes from the
testcase, falling back to the file or name of the suite; the message is the first line of `message`
(or of the text of `failure`), falling back to "failed". Name, file, and message are truncated (300,
300, 500 characters).

**Cancellation.** A task's runs are cancelled when the task leaves `running` (completed, failed,
"Stop", tab closed, or agent exited) and a workspace's when it's archived or removed. On app exit all
runs in progress are cancelled (task and manual) and it waits, at most 12 s in total, for their process
trees to terminate, before saving the boards; without runs in progress the exit doesn't wait. The
cancelled run ends `error` ("cancelled") without reading the JUnit. The process and all its descendants
(cmd, npx, node, browser) are killed: on Windows with `taskkill /PID <pid> /T /F`; in WSL first the
Linux processes whose environment contains the marker `CLI_COMPANION_RUN=<unique marker>` (inherited by
descendants; the script runs in the distro and receives the marker as an argument), then the `wsl.exe`
tree. The same applies to the timeout and to the `setup`/`cleanup` hooks.

**Persistence.** `Task.e2e_run` holds the last run (even `running`) and is cleared when a new attempt
starts (retry). The outcome replaces `running` only if the `run_id` is still the task's. At conclusion
`complete_task` copies the run into `TaskReport.e2e` for every task kind (also `failed` and review); if
the run finishes later, the outcome updates the copy in the report too. On load the `running` runs
(also in the report) become `error` with the interruption note, because the process no longer exists.

**Manual run** (UI, per repository, outside any task): Tauri commands `e2e_run_repo` and
`e2e_last_result` (see "Tauri commands and events"). It starts in the repository folder, requires the
`e2e` configuration, returns the `running` run, and emits `e2e-update` at start and at end. The last
outcome lives only in memory (per repository, lost at restart).

### The delivery block

It applies only to `complete_task` with `status: "completed"` of a `work` task with `e2e: true`. Tasks
not flagged and reviews: no block; `failed` is always accepted. The current fingerprint is computed
outside the lock (`git rev-parse HEAD HEAD^{tree}` + `git status`). The refusal leaves the task `running`
with the error `complete_task rejected: <reason> The task stays in progress.`, for:

- no run ("this task requires a passed E2E run on the delivered code. Call run_e2e...");
- a still-`running` run;
- the last run `failed` (failed tests out of total and the first 3 names) or `error` (with the error);
- a `passed` run on different code: **`tree` and `changes`** are compared, not the commit, so a squash
  or rebase leaving the same tree passes; the message reports commit then and now and whether the
  uncommitted changes differ; without a saved fingerprint or with git unreadable: "cannot verify the
  code against the last E2E run ... Run run_e2e again".

Configuration removed after assignment: no block; the task completes with the note `E2E check skipped:
the repository no longer has E2E tests configured`.

**Assumption.** In `push` and `pr` modes the worker pushes **before** `complete_task` (the delivery
steps put the E2E before the push). The block guarantees that a flagged task never becomes `done`
without a passed E2E run on the delivered code; the "E2E before push" order is ensured only by the
instructions (the app can't prevent an earlier push).

## Review tasks

Backend contract. The UI is described in "Review UI".

A **review** is a `kind: "review"` task that verifies the work of other tasks. It's a normal queue task
with `depends_on` on all the tasks of a goal: the scheduler starts it when they're all `done` (no
scheduler change).

- **Who creates it**: Task Intake, when needed, including it in the proposal (no automatism in the
  app). It must have at least one dependency.
- **Who runs it**: a **reviewer** (`whoami` → `role: "reviewer"`), with its own instructions
  (`reviewer_instructions.md`) and the tools described in "MCP tools". It doesn't modify tracked
  files, doesn't commit/push/merge/branch, and leaves the checkout as it was; in PR mode it verifies
  the integrated state with `git fetch origin` and `origin/<base>`. It reads the specs with
  `get_task_details`, the diffs of the reviewed tasks, runs the requested build and tests, if a
  reviewed spec has E2E scenarios it runs the E2E suite on the integrated state and checks that every
  scenario has a test (scenario without a test or failing test = real defect), checks every "Done
  when" and the end-to-end goal (including the integration between tasks). It reports only real
  defects: missed goal, bugs, regressions, missing tests, security, and the **clear violations of the
  engineering standard introduced by the reviewed tasks' diffs** (missing or non-failing tests, a file
  grown beyond the threshold or with mixed responsibilities, duplicated existing helpers, ignored
  errors, outdated documentation, reports declaring checks not executed, concurrency or UI rules
  violated when they apply), each with the cited rule (number and name) and the code location
  (`file:line`). Style, taste, optional improvements, and preexisting code outside the diffs go in
  `findings` as suggestions, never in a fix task.
- **E2E**: if at least one reviewed task has `e2e: true` **and** the review's repository still has the
  `e2e` configuration, the reviewer instructions receive at the end a paragraph (`E2E_REVIEWER`):
  `run_e2e` on the integrated state, `get_e2e_result` with `wait_seconds: 25` until it's no longer
  `running`; a `failed` or `error` outcome = verdict `issues` with the failed tests (or the error) in
  `findings`; the outcome must be cited in the `summary`, and the app attaches the run to the report
  (`e2e`). The review has no delivery block.
- **Folder without git**: the review of a task in a folder without git (free mode) has no worktree,
  integrated branch, commit, or PR: the reviewer instructions receive at the end a paragraph saying to
  ignore the git instructions and to review the files directly in the folder (see "Folders without
  git").
- **Outcome**: `complete_task` with `verdict` `passed` or `issues` (+ `findings`), saved in the
  `TaskReport`. A completed review always goes to `done`, even with `issues`; if it can't be run,
  `status: "failed"` and it stays `failed`.
- **Problems**: the reviewer looks at the queue with `list_tasks`, then calls `propose_tasks` with
  self-sufficient fix tasks (Goal, Context, Constraints, Done when, Verify; in the task text language)
  plus a new `review` that depends on the fixes and restates the goal, then `complete_task` with
  `verdict: "issues"`. There's no proposal to accept: `Board::queue_review_fixes`
  (`board/review_fixes.rs`) immediately queues the tasks, **in front of the first `queued`**, and each
  receives `origin` = the review's id. The **gate** is the proposal's new review (or all the proposed
  tasks if there's none). Every `queued` or `standby` task outside the proposal that depends, directly or not, on
  the review or the reviewed tasks, plus the ids of the optional `blocks` parameter, waits for the
  gate: it's added to its `depends_on`. Only queued and standby tasks are rewritten: a `running` task can't
  be blocked (it has its worker and dependencies are read at start), `done` and `failed` stay as they
  are; `blocks` with a task outside the queue and standby, the review itself, or a task of the proposal is an error. The
  validation is all-or-nothing: a cycle (a fix that depends on a task that must wait for the fixes),
  too many dependencies, or an exceeded limit refuses the proposal without touching the board. The
  result is `{ status: "accepted", tasks, waiting, message }` (`waiting` = already-queued tasks that
  now wait). The reviewer doesn't wait for the fixes to run.
- **Notification**: every accepted proposal emits `task-notify` with `kind: "fixes"` ("<review
  title>: N fixes queued[, M tasks waiting]"); the toast leads to the reviewer's tab.
- **No infinite loop**: the new review rechecks the fixes and, if it finds other problems, queues new
  ones; the user can always cancel or delete queued tasks.

## Planning tasks

Backend contract. A **planning task** is a `kind: "plan"` task: a coding agent explores the repository
read-only, writes the specs, and ends with a task proposal, or with the questions for the user. It's a
`kind` and not a Bot because it delivers no code: no branch to integrate, no delivery instructions.
Pure rules in `board/plan.rs`, automation side in `automation/planner.rs`.

- **Who creates it**: only the app, with the internal API `automation::create_plan_task(st, host,
  ws_id, &PlanRequest { title, task, model?, repo?, bot? })`. Until 0.31 the Agents HUB called it,
  with the Bot chosen by the secretary. In 0.32 the HUB was removed and no part of the app calls it
  yet: choosing the kind in the New task dialog arrives with phase 3 of the
  [plan](design/piano-ui-essenziale.html). With a Bot, the task's agent, model, effort, and skill are
  the copy of the Bot's (as for proposed tasks, see point "Bot." above); an unknown, disabled, or
  `plan`-less Bot is an error, with no fallback. The task enters **directly into the queue** (no
  proposal), with the id generated from the title as `task_create` and, without a Bot, the workspace's
  agent; `model` absent = the Bot's or, without a Bot, the workspace's worker model. Title, text,
  model, and repo are validated like any task; the workspace must not be archived and the plan's
  folder can be a git repository (worktree, as always) or not (runs in place read-only, see "Planning
  in a folder without git"). The repository, if indicated, must exist.
- **Never from outside**: `propose_tasks` (Intake, reviewer, planner), `update_task`, `task_create`,
  and `task_update` refuse `kind: "plan"`. `task_create` doesn't expose it on purpose: the plan goes
  only through `create_plan_task`. A queued `plan` is modified (title, text, model…) but doesn't
  change kind and doesn't accept `e2e: true` ("a plan task cannot require E2E tests"). `depends_on` is
  allowed but not required.
- **Execution**: always in a `task/<id>` worktree from the base (except in a folder without git, see
  "Planning in a folder without git"), even in the modes without worktrees: the planner never touches
  the user's working copy, and a worktree is simpler to guarantee than a "don't write" entrusted to the
  instructions. No `setup` hook, no `local_merge` precondition. The scheduler counts it in
  `max_parallel` but it **doesn't occupy the repository**: in in-place modes it can run next to the
  checkout's `work` task.
- **Who runs it**: a **planner** (`whoami` → `role: "planner"`), with the instructions of
  `planner_instructions.md` (derived from `agents/presets/task-intake.md`): read-only exploration, queue
  read to avoid duplicates and find dependencies, self-sufficient tasks (Goal, Context, Constraints,
  Done when, Verify), sizing, goal review, E2E scenarios if the repository has a suite. Differences
  from Intake: no user in the terminal, no modifications or commits, at most **one** proposal and then
  `complete_task`; if the request is too ambiguous it proposes nothing and closes `completed` with a
  `summary` starting with "Questions for the user:" and the numbered questions. If the request is only
  a question and asks for no modifications (or the Bot's skill asks for it) it proposes nothing and
  closes `completed` with a `summary` starting with "Answer:" and the answer: never to avoid proposing.
- **Interface**: "Planning" badge (`PlanBadge`, `lib/plan.ts`) on cards, rows, nodes, Task panel, and
  detail; in the detail a concluded `plan` with "Questions for the user:" shows the questions
  prominently ("Planner questions"), one concluded with "Answer:" the "Answer" badge (`PlanAnswerBadge`)
  and the answer. The available actions are those of `allowed_actions`, as for every task.
- **Outcome**: `complete_task` without `commit`, `pr_url`, `verdict`, `findings` (see "MCP tools");
  `done` → tab closed → worktree removed and branch deleted (`-D` in `pr`, `-d` otherwise), never
  merge, push, or PR. A `failed` plan keeps the worktree for retry, like every task; deleting it cleans
  it up.

### Planning in a folder without git

A workspace can contain multiple projects: the root may not be a git repository, the direct
subfolders may be (e.g. `backend/` and `frontend/`), or none is. A plan of a folder without git (the
root or a subfolder indicated by `repo`) has no worktree to create and runs in place. Code in
`automation/planner/root.rs`.

- **When**: decided at start (`prepare_start` → `planner::root::start`), deterministically: a `plan`
  task without an already-registered worktree whose folder doesn't answer `true` to `git rev-parse
  --is-inside-work-tree`. There's no longer any "no repository" error: without git the folder is simply
  in free mode. With a git folder everything stays as is (worktree).
- **Start**: `cwd` = the folder; no worktree, branch, base, fetch, or setup, and no check on the
  checkout or the delivery mode. The scheduler treats it like every `plan` (doesn't occupy the
  repository), but two tasks of the same folder without git don't run together.
- **What it knows** (`get_task`): to the planner instructions is added `prompts/planner_root.md`
  (English): it works in a folder that isn't a git repository; strict **read-only** (no created,
  modified, or deleted files, no git commit/checkout/stash, no installs or builds that write); it
  lists the detected git repositories and says that every folder without git (the root included) runs
  its tasks in free mode, without git steps and without `e2e`. The `environment` (`planner_environment`)
  says root, repositories, and working folder, without a worktree.
- **Proposal**: a task can have `repo` equal to a git repository, to another existing folder of the
  root, or no `repo` (the root itself). The "every task must have a detected repo" check is gone; the
  usual checks apply (`ensure_repos`, `e2e` refused in folders without git).
- **Read-only check**: remains only for git repositories. At start the app saves for each repository
  `HEAD` and `git status --porcelain --untracked-files=all`. At tab close (after `complete_task`,
  completed or failed, or at an earlier closed tab; also for a worker that never started) it rereads
  the state on a thread (`Effect::ReadOnlyCheck`) and compares. If a repository changed, the task stays
  concluded as it is but receives the note "the planner modified files in: backend, frontend (it was
  supposed to work read-only)" (appended to the existing one) and an `attention` warning. Nothing is
  undone. A repository that can't be read (git missing, error) is written to the logs and not compared.
  In folders without git there's no comparison: read-only is entrusted to the instructions.
- **End**: no diffstat, no worktree to remove or branch to delete.

## Folders without git

Free mode (`no_git`): when a task's folder (the workspace root or the `repo` subfolder) **isn't a git
repository**, the task runs directly in that folder, whatever the workspace delivery (`pr`,
`local_merge`, `push`, `commit`). No worktree, branch, commit, merge, push, or PR: delivery is the files
left in the folder and the `complete_task` report, which lists the changed files. Code in
`automation/worktrees/start/free.rs` (start) and `board/texts/free.rs` (texts).

- **Rule**: `ensure_repos` no longer refuses a folder without git with `pr`/`local_merge`; the folder
  must exist, though. If git isn't available on the system it's an error ("git is not available: …")
  only with the modes with a branch (`pr`/`local_merge`); with `push`/`commit` the folder counts as
  without git.
- **`no_git` field** (`Task.no_git` / `TaskView.no_git`, bool, omitted if `false`): fixed at creation
  and acceptance for queued tasks (needed by the UI and the scheduler) and reread with authority at
  start. A retry that already has a worktree is always a git task.
- **Start**: `cwd` = the folder; no fetch, worktree, base, `setup` hook. A plan runs in place read-only
  (see "Planning in a folder without git").
- **Instructions** (`get_task`, in English): in place of the git delivery steps there's "free mode
  (the folder is not a git repository)": work in the folder, there's nothing to commit or push, don't
  delete or undo others' changes, and close with `complete_task` `completed` with a summary listing the
  changed files (created, modified, deleted). The `environment` says the folder isn't a repository.
- **Task end**: no diffstat, no worktree cleanup; the worktree reconciliation ignores them.
- **Scheduler**: two tasks of the same folder without git never run together, even in parallel mode
  (they share the folder).
- **Review**: reviews the files directly in the folder (see "Review tasks").
- **E2E**: an `e2e` task in a folder without git is refused at creation, proposal, acceptance, and edit,
  and fails at start, because the delivery block requires a git fingerprint of the code ("task '<id>':
  e2e needs a git repository: <folder> is not one … Remove e2e or ask the user to run git init there").
  Manual E2E runs work.
- **UI**: in the Dependency graph node, where the branch otherwise is, a `no_git` task shows "folder
  without git" with the tooltip "Free mode: the folder is not a git repository, the worker works
  directly there without branches or commits" (`isNoGit`, `NO_GIT_HELP` in `lib/board.ts`).

## Proposals (approval)

- `propose_tasks` adds a `Proposal` to the board → `board-update`.
- UI: a "Proposal from Task Intake" card at the top of the workspace's Task panel (and in the Tasks
  Manager) with title(s), spec excerpt, dependencies, model, and **Discard** / **Accept**. No edits from
  the card: to change it the user asks Intake, which can fix it (`update_proposal`) or discard it
  (`discard_proposal`).
- Accept → the tasks enter the queue (`queued`, at the bottom, in the proposal's order) after a new
  validation; if it fails (e.g. an id taken meanwhile) the card shows the error.
- Discard → the proposal disappears. No feedback to Intake.
- A reviewer's fixes don't go through a proposal: they enter the queue immediately (see "Review
  tasks"). `source_task` remains for the planner's proposals.

### Settings proposals

- `propose_settings` adds a `SettingsProposal { id, source_tab, created_at, reason, patch }` to the
  board (field `settings_proposals`, a cap separate from the task proposals) → `board-update`. The view
  also exposes the **current** values of only the touched fields and the list of **sensitive** fields.
- Sensitive fields (they run commands or widen permissions): `worker_permission`,
  `worker_agents[<agent>].allow`, `worker_agents[<agent>].deny`, `launches`, `default_launch`,
  `repos[<repo>].setup`, `repos[<repo>].cleanup`, `repos[<repo>].e2e` (if set; removing it isn't
  sensitive).
- UI: a "Settings proposal" card at the top of the Task panel (and in the Tasks Manager): reason and,
  per field, the **before → after** comparison (long texts compressed with "Show all"; lists as
  removed/added rows; repositories grouped by folder). Sensitive fields are highlighted with a warning.
  **Discard** / **Apply**. No edits from the card.
- Apply → the patch is **revalidated** on the workspace of that moment (it may have changed since the
  proposal) and applied; if revalidation fails the card shows the error and the proposal remains.
  Delivery and time windows realign the scheduler. Discard → the proposal disappears. No feedback to
  the agent.
- Tauri command `settings_proposal_decide(workspace_id, proposal_id, accept: bool) -> { board:
  BoardView, workspace: Workspace | null }` (`workspace` set if applied).

## Plugin skills and Bots

Registry in the app (`agents`): `Preset { id, name, skill }` (the plugin skills; the launches are the
Bots) with the SKILL.md (English) included with `include_str!`. The package of every integration that
declares `plugin-skills` (the `PluginSkills` contract, only `skill_path`) contains every preset's skill
(for Claude Code `skills/<id>/SKILL.md` in the plugin; no more `orchestrate`/`workflow`: installation
removes the obsolete folders). The skills have no quick launches of their own (no "Launch with…"
submenu): a session guided by a plugin skill only starts as a **Bot** (`bot:<id>`, `bots/launches.rs`),
which carries agent, model, effort, and skill in its configuration (`bots.json`). A Bot with `work`
among its `kinds` (General, Bug Fixer, Refactorer, Test Writer, Docs Writer, Git Operator, Release,
and the user's Bots with `work`) launched in a tab also receives the **interactive variant of the
engineering standard** as system instructions, restore after a restart included (see "Engineering
standard" in "Delivery instructions"); Intake, Setup, Skill Wizard, Project Manager (empty `kinds`),
the `review`-only or `plan`-only Bots, and pure agent tabs don't receive it. The default Bots `intake`,
`setup`, `skill-wizard`, and `project-manager` use the `task-intake`, `project-setup`, `skill-wizard`,
and `project-manager` skills (see [PROJECT.MD](PROJECT.MD), "Project Manager Bot"); `code-answer` and
`bug-fix` are worker skills of the `quick-answer` and `bug-fixer` Bots (see below and "Default Bots");
`code-research`, `test-qa`, `docs-writer`, and `safe-refactor` are the worker skills of the
`researcher`, `test-writer`, `docs-writer`, and `refactorer` Bots; `git-ops` and `release-prep` are the
worker skills of the `git-operator` and `release` Bots, off by default (see "Default Bots"). A Bot with
a plugin skill requires an agent that declares `plugin-skills`. A skill never names an agent or a
model: it reads them from `get_workspace_settings.agents`.
- Migration: a `default_launch` saved as `builtin:orchestrator` or `builtin:preset:task-intake` becomes
  `bot:intake` (`builtin:preset:project-setup` → `bot:setup`, `builtin:preset:skill-wizard` →
  `bot:skill-wizard`, `builtin:preset:<preset>@<agent>` → `bot:<bot>-<agent>`, a derived Bot created
  once at startup): see DESIGN.MD, `launch_migration/`. An earlier version of the app sets the migrated
  files aside.
- First skill: **`task-intake`**, name "Task Intake". Skill (English): welcome the request; ask
  questions only if needed; explore the repository (files, conventions, tests, verification commands,
  CLAUDE.md); if the work is large split it into a few tasks with dependencies; show the user in chat
  every task (title + spec) before proposing it; then `propose_tasks`; explain that approval happens in
  the Task panel. Spec model: **Goal, Context, Constraints, Done when, Verify** (commands). Never
  implement the work and don't merge; it may do on its own only micro-modifications of text
  (documentation, markdown, typos, notes), never code, and afterwards it shows the result and asks
  whether to commit, commit and push, pull request, or leave them uncommitted; it may use `list_tasks`,
  `get_task_details`, `update_task`, `delete_task` for the queue state and `get_proposal`,
  `update_proposal`, `discard_proposal` to fix or discard its own pending proposals. Every task always
  has `bot`, chosen among the enabled Bots of `get_workspace_settings.bots` with a `ready` agent whose
  `kinds` include the task's `kind`, and among those the one whose `task` matches the work (the skill
  names no fixed Bot ids, so new Bots are chosen too), otherwise it warns the user; `model` is only an
  optional override when a tier different from the Bot's is needed (`tier: "standard"` for well-defined
  work, `"strong"` for design/risk), read from `get_workspace_settings.agents` and never from memory;
  `agent` is omitted (it must match the Bot's). The spec must be enough for a worker that doesn't see
  the conversation. When the request produces 2 or more tasks (or a single risky task or the fix of a
  hard bug) it adds at the end of the proposal a final **review** (`kind: "review"`, a Bot whose `kinds`
  include `review` with a `strong`-tier model, if the user wants an independent check also on another
  agent (a Bot that uses it), `depends_on` on all the proposal's tasks); the user can discard it.
- The terminal panel shows the **INTAKE** badge on the header of tabs started by a Bot with the
  `task-intake` skill.
- **Task Intake and the Project.** With the Project on (`get_project` among its tools) Intake reads
  `get_project` at the start and sets `goal` on tasks when the request clearly belongs to an open goal
  (in doubt it omits it without asking); for roadmap, goals, backlog, and decisions it doesn't use
  `propose_project_changes` but points to the Project Manager. With the Project off the skill changes
  nothing.
- Task Intake knows about the settings tools: if the request concerns the workspace configuration and
  not the work on code, it doesn't create a task but uses `get_workspace_settings` / `propose_settings`,
  or suggests Project Setup.
- **E2E scenarios (optional)**: if the project already has an E2E suite (`playwright.config.*`,
  `cypress.config.*`, `e2e/` or `tests/e2e/` folders, a `test:e2e` script, pytest-playwright), for
  tasks that change a visible flow the spec contains an **E2E scenarios** section: a numbered list
  starting point -> actions in plain words -> observable outcome (with the negative case if it counts),
  never selectors, repeated in "Done when". Tasks without visible flows have no scenarios. Without a
  suite Intake writes no scenarios and doesn't propose setting one up. Only at the user's explicit
  request does the setup task include Playwright (unless a framework is already in use), `webServer` on
  the `CLI_COMPANION_E2E_PORT` port with a consistent `baseURL`, a `junit` reporter on
  `e2e-results/junit.xml` and `html` (`open: "never"`), a base test, and the browsers documented in the
  README.
- **`project-setup`**, name "Project Setup" (default Bot `bot:setup`, skill
  `/cli-companion-notify:project-setup`). The agent with which the user configures the workspace and
  the way workers work in it. Skill (English): proposals only, no direct modification of files or
  settings, no state-changing git; it reads `get_workspace_settings` first; it explores the repository
  and sub-repositories read-only to derive the worktree configuration (ignored but needed files →
  `copy_ignored`; docker-compose/Dockerfile → service and `container_root`; package manager → `setup`
  commands after creation and `cleanup` before removal; default branch → `base_branch`); repeatable
  setup commands (on retry they're redone) and on a single line, with variables in the workspace
  shell's syntax (`%WORKTREE%` with `shell: cmd` on Windows, `$WORKTREE` with `shell: sh` on WSL, Linux,
  and macOS). PHP projects managed by **Lampo** (only `windows` workspaces, `lampo.exe` installed and
  the repository registered in Lampo): it proposes in `setup` `lampo.exe worktree up "%WORKTREE%" --db
  shared --json` and in `cleanup` `lampo.exe worktree down "%WORKTREE%"` (full path in quotes), so
  every worktree has its preview site; with `delivery.parallel` and tasks touching the schema it asks
  between a `shared` and a `fresh`/`clone:<db>` DB (with `fresh` it adds the migrations, with one DB
  per worktree it adds `--drop-database` and warns that the copied `.env` still points at the parent's
  DB). One question at a time and only if it changes the configuration; it proposes only the fields to
  change; it shows the before → after and the why in chat; then `propose_settings` with a clear
  `reason` (correcting and retrying on a validation error) and ends the turn explaining that the
  proposal waits in the Task panel, without waiting or polling. Sensitive fields (permissions,
  allow/deny, launches, `setup`/`cleanup`): only if needed or if the user asks, with the risk
  explained, never `bypass` without an explicit request. It explains the delivery modes and that the
  worktree configuration applies only with parallel modes. It talks with the user in their language;
  rules and texts for the workers in English, unless requested otherwise.
- **Worker skills** (`code-answer` "Code Answer", `bug-fix` "Bug Fix", `code-research` "Code Research",
  `test-qa` "Test QA", `docs-writer` "Docs Writer", `safe-refactor` "Safe Refactor", `git-ops` "Git
  Ops", `release-prep` "Release Prep"): loaded by a worker whose Bot names them (see `get_task.skill`);
  the `description` limits activation to a cli-companion task whose Bot names the skill, because the
  plugin skills also appear in interactive sessions. Sections `When this applies`, `Rules`, `Workflow`,
  `Report`; they don't repeat the worker standard or the delivery instructions (see POOL.MD §5).
  `code-answer` (`plan` task): read-only, git read-only, no proposal, `summary` starting with "Answer:"
  in at most 10 lines in the question's language. `bug-fix` (`work` task): reproduces first (a failing
  test or documented steps), fixes the cause, the reproduction stays as a regression test; if the bug
  doesn't reproduce `ask_user` or closes `failed` with the tried steps; report with cause, fix, and
  test. `code-research` (`plan` task): read-only, experiments only with build/test whose output git
  ignores, external sources cited (only with the network), task proposal only if requested; otherwise
  an "Answer:" outcome with `Question`, `Findings`, `Options` (pros, cons, relative effort),
  `Recommendation`, `Open points`. `test-qa` (`work` task): existing framework and conventions, no new
  framework without a request, deterministic tests; a test revealing a bug isn't "fixed" but goes in
  `follow_ups`. `docs-writer` (`work` task): reader and language from the spec (default the request's
  language), no jargon and numbered steps for a non-technical reader, every command or path cited
  verified in the repository, code touched only in comments. `safe-refactor` (`work` task): green
  tests first (written first if missing), small verified steps, no change of behaviour, API, or
  formats; report with the steps and the proof of equivalence. `git-ops` (`work` task, blocking
  rules): never force-push on shared branches nor rewrite the history of main or the base branch;
  `reset --hard`, `clean -fd`, `branch -D`, `stash drop`, and deleting remote branches only after an
  `ask_user` listing what's lost; before every destructive operation a `backup/<date>` reference (tag
  or branch); git in the task's worktree unless requested; never `stash` on the shared stack without a
  single message; a task without its own commits skips commit, push, PR, and merge of the delivery and
  closes `completed` without `commit` (in PR mode `gh pr create` would fail); report with commands,
  before/after state, and how to go back. `release-prep` (`work` task): without release instructions in
  the repository it closes `failed` asking to document them; version bump and changelog from the
  integrated commits; only the documented build and publish commands; publication, remote tags, and
  deploy only after an `ask_user` with the summary.
- **New skills and package.** The package version of both integrations depends on the text of all the
  skills (`plugin_version` in `agents/claude_code/plugin.rs`, `version_of` in
  `agents/opencode/plugin.rs`): a new or changed skill makes readiness `outdated` until the user updates
  the package, and only after the update does the agent see it (for OpenCode `SKILL_IDS` in the
  generated `index.ts`).

### Default Bots

`PRESETS` in `bots/presets.rs`, 15 entries (13 on and 2 off at creation, the `enabled_by_default`
field), all with the workspace's agent (`agent: None`) and a tier model, never by name: they apply with
every agent. The `task` (English) is what the planner and Intake read to choose the Bot; the texts are
**exclusive**, so every request has a single suitable Bot: among the Bots of the same `kind` the
initial verb isn't repeated (test `the_tasks_of_the_bots_of_a_kind_start_with_different_verbs`).

| Id | Name | `task` | Model | Effort | Skill | Kinds |
|---|---|---|---|---|---|---|
| `general` | General | General-purpose coding agent: new features and any change no specialized bot covers. | the workspace's worker model | — | — | `[work]` |
| `intake` | Intake | Turns requests into queue tasks. | `strong` | high | `task-intake` | `[]` |
| `setup` | Setup | Configures the workspace and the worker rules. | `standard` | medium | `project-setup` | `[]` |
| `skill-wizard` | Skill Wizard | Creates and manages global skills. | `standard` | medium | `skill-wizard` | `[]` |
| `reviewer` | Reviewer | Verifies the integrated result of finished tasks and proposes fixes. | `strong` | high | — | `[review]` |
| `planner` | Planner | Plans changes to the project: explores the repository read-only and proposes queue tasks. | `strong` | high | — | `[plan]` |
| `quick-answer` | Quick Answer | Answers a quick question about the code or its git history, read-only, in a few lines. Changes nothing and proposes nothing. | `standard` | low | `code-answer` | `[plan]` |
| `bug-fixer` | Bug Fixer | Fixes a reported bug: reproduces it, adds a failing regression test, fixes the root cause and verifies. | `strong` | high | `bug-fix` | `[work]` |
| `researcher` | Researcher | Researches a technical question in depth, read-only: options, feasibility, risks and effort, in a structured report. May propose tasks only if the user asked for them. | `strong` | high | `code-research` | `[plan]` |
| `test-writer` | Test Writer | Adds or improves automated tests for existing behaviour, following the project's test conventions; changes production code only to make it testable. | `standard` | medium | `test-qa` | `[work]` |
| `docs-writer` | Docs Writer | Writes or updates documentation (README, guides, comments) for the stated audience and language; does not change behaviour. | `standard` | medium | `docs-writer` | `[work]` |
| `refactorer` | Refactorer | Restructures existing code without changing its behaviour, in small verified steps, with tests run before and after. | `strong` | high | `safe-refactor` | `[work]` |
| `git-operator` | Git Operator | Performs git maintenance asked by the user (branch cleanup, conflict resolution, reverting a change) safely: never rewrites shared history or force-pushes. | `strong` | medium | `git-ops` | `[work]`, off |
| `release` | Release | Prepares a release: version bump, changelog and release notes from the merged work; never publishes, tags remotely or deploys without the user's explicit confirmation. | `strong` | high | `release-prep` | `[work]`, off |
| `project-manager` | Project Manager | Manages the project over the long term: roadmap, milestones, goals, backlog and decisions; turns the goals that are ready into queue tasks. | `strong` | high | `project-manager` | `[]` |

- **Quick Answer** is a `plan` Bot because `plan` runs read-only (isolated worktree) and its report is
  read whole in the task detail: it closes with the "Answer:" outcome (see "Planning tasks"), without
  proposals. `standard` tier and `low` effort because it's the most frequent request; on OpenCode the
  effort is discarded.
- **Bug Fixer cost.** It's `strong`/`high`: where before a bug ended on `general` with the workspace's
  worker model, now the planner chooses the dedicated Bot and the average cost of a fix rises. It's
  intended (fix quality); whoever wants to spend less changes its model or effort in Settings ›
  General › Bots, or disables it. The same goes for Refactorer (`strong`/`high`: an unnoticed regression
  costs more than the model).
- **Researcher and Quick Answer** are both `plan`: Quick Answer for a pointed question (a few lines,
  `standard`/`low`), Researcher for an analysis (options, feasibility, risks, effort; `strong`/`high`)
  that closes with an "Answer:" report or, only if the user asked for it, with a task proposal like the
  Planner.
- **Git Operator and Release are born off** (`enabled_by_default: false` in `BotPreset`; a new file,
  migration 6→7, and "Restore missing defaults" create them with `enabled: false`; "Restore default" on
  an existing Bot doesn't change its enabled state). Why: they're the only Bots with effects outside the
  delivery flow. Git Operator uses git commands that touch the shared repository (delete branches, undo
  a change) and often closes without commits; Release prepares version, changelog, and notes and, only
  after a confirmation `ask_user`, publishes, creates remote tags, or deploys: external, irreversible
  effects that depend on the project. Off, the board rejects them ("task '<id>': Git Operator is
  disabled: enable it in the bots settings"); `get_workspace_settings.bots` shows them with `enabled:
  false`, so the planner, instead of proposing, closes with a question naming the Bot to enable
  (`board/prompts/planner_instructions.md`). **How to enable them:** Settings › General › Bots, Bot
  editor, the "Active" checkbox; for Release it's best to first document the release commands in the
  repository (the `release-prep` skill, without instructions, closes `failed` asking to write them) or
  give it a user skill with those commands.
- **Migrations** (`bots.rs`, frozen steps in `bots/migrations.rs`; `bots.json` at `schema_version` 8):
  `add_answer_and_fix_bots` (3→4) adds at the end Quick Answer and Bug Fixer if the id is missing, once
  (a deleted Bot doesn't come back, a name already taken among the Bots becomes "Quick Answer 2");
  `exclusive_general_and_planner_tasks` (4→5) gives `general` and `planner` the new `task` **only if
  it's still the old preset text** ("General-purpose coding agent.", "Explores the repository read-only
  and proposes queue tasks."): a custom text stays; `add_research_and_work_bots` (5→6) adds at the end
  Researcher, Test Writer, Docs Writer, and Refactorer, on, with the same rules as 3→4;
  `add_git_and_release_bots` (6→7) adds at the end Git Operator and Release, **off**, with the same
  rules (a taken name becomes "Git Operator 2"); `add_project_manager_bot` (7→8) adds at the end
  Project Manager, on and interactive-only, with the same rules ("Project Manager 2" if the name is
  taken). In 0.32 a new step removes the session name pool and the bot images from the file; the Bots
  remain. With the secretaries, `bots::rename_bots_named_like_secretaries` was also removed, which at
  startup renamed the Bots carrying a secretary's name.
- **Non-default examples** (ideas to create in Settings › General › Bots; the app doesn't create them):
  - *Security Reviewer*: `kinds` `[review]`, `strong` tier, `high` effort, a user skill with the
    organisation's security checklist, for a second independent review. It isn't a default because it
    would double the cost of every review.
  - *Bot on another agent*: for example a Reviewer on OpenCode, for a check by a different model. The
    planner already allows it ("a Bot that uses that agent",
    `board/prompts/planner_instructions.md`) and the derived Bots (`bots/derived.rs`) are a case of it.
  - *Stack Bot*: `kinds` `[work]` and a user skill with the project's conventions (framework,
    structure, commands), created with Skill Wizard; the `task` says which part of the project it's for.

## Time windows (simplified)

`schedule.json` stores `enabled`, `windows`, `keep_awake`, `queue_mode` and `global_max_parallel`. Per workspace `use_schedule: bool`
(`#[serde(default)]`; migration: `auto_orchestrate.enabled == true` → `true`). Command
`set_use_schedule(id, bool) -> Workspace`.
- Scheduler gate: with schedule `enabled` and `use_schedule`, no task starts outside the window (the
  running ones finish).
- Prevent standby (`keep_awake`): the PC stays awake while there's at least one `running` task in any
  non-archived workspace.
- A 30 s timer as today to notice window openings (restarts the scheduler) and for the `schedule-state`
  event.

## Workspace: migrations

- `worktree_setup` (old setup command): if present and `repos["."].setup` is empty, it becomes
  `repos["."].setup = [cmd]`; the field disappears.
- `auto_orchestrate` → `use_schedule` (see above); the field disappears.
- `delivery` absent → default `{ mode: "commit", parallel: false, merge_method: "squash" }`.

## Tauri commands and events

camelCase arguments on the JS side.
- `board_get(workspace_id) -> BoardView`
- `board_set(workspace_id, max_parallel?, paused?) -> BoardView`
- `task_create(workspace_id, spec) -> BoardView` (an id generated from the title as `task-<n>`, manual,
  without a proposal; `kind: "plan"` isn't allowed, see "Planning tasks").
- `task_update(workspace_id, task_id, patch) -> BoardView` (same rules as `update_task`).
- `task_action(workspace_id, task_id, action) -> BoardView`, `action` is a `TaskAction` (see "Allowed
  actions"; an unknown string is refused in deserialization) ∈ `retry` (failed → queued at the bottom) |
  `retry_standby` (failed → standby) | `standby` (queued → standby) | `release` (standby → queued at the bottom) |
  `mark_done` (failed → done by hand: keeps report and worktree, unblocks dependents, doesn't verify or
  integrate the work) | `stop` (running → failed, closes the tab) | `delete` | `delete_cascade` |
  `to_top` (queued → first in the queue). `delete_cascade` removes a queued/standby/failed task together with
  the non-`done` tasks that depend on it, even indirectly (the `done` ones stay and lose the
  reference): if one of the tasks to remove is `running` it answers `cannot delete: <ids> are running,
  stop them first` without touching the board; every removed task's worktree is cleaned up. It's only a
  user action: the MCP tool `delete_task` doesn't expose it.
- `queue_move(workspace_id, task_id, before_workspace_id?, before_task_id?) -> BoardView` moves
  a queued task before another queued task across projects. Supply both target IDs or neither
  to move to the end. Other affected boards emit `board-update`.
- `task_move(workspace_id, task_id, before_id: Option<String>) -> BoardView`: reorders a `queued` task
  (before `before_id`, or at the bottom).
- `e2e_run_repo(workspace_id, repo?: String) -> E2eRun`: manually launches the repository's E2E
  (`repo` absent = the root) in its folder; returns the `running` run immediately. Errors (Italian):
  "E2E not configured for the repository", "an E2E run is already in progress for this repository", "no
  free local port for E2E: try again in a moment".
- `e2e_last_result(workspace_id, repo?: String) -> E2eRun | null`: the repository's last manual outcome,
  in memory only.
- `e2e_open_report(workspace_id, task_id?: String, repo?: String)`: opens with the default application
  the JUnit file of the task's last run (`task_id`) or, without it, of the repository's manual one. The
  backend derives the path (the task's worktree or the repository folder + `junit`, for WSL workspaces
  converted to a `wsl.localhost` UNC path of the distro), never the frontend. Errors (Italian): no run,
  report no longer present (folder cleaned up).
- `proposal_decide(workspace_id, proposal_id, accept, task_ids?, standby?) -> BoardView`. Set `standby: true` to hold all accepted tasks or just the selected IDs. The app's automatic acceptance uses
  the same function (`proposal_decide_with`), never this command.
- `settings_proposal_decide(workspace_id, proposal_id, accept) -> { board, workspace? }` (see "Settings
  proposals").
- `task_answer(workspace_id, task_id, question_id, text)`: answers the pending question of a worker (see
  "Answering a question"). Errors in Italian (`AnswerError::message`): already answered, the worker isn't
  waiting, text not sent. The updated board arrives with `board-update`.
- `set_delivery`, `set_use_schedule` (workspace), `schedule_get`/`schedule_set` accept `per_project` or `global`. `ScheduleState.global_max_parallel_limits` supplies the bounds.
- `workspace_detect_repos(workspace_id)` unchanged.
- `automation_tab_closed(tab_id)`: the frontend closed an automatic tab (user, app, or shell exited);
  the backend closes the worker and, if the task is concluded, starts cleanup. `automation_sessions() ->
  AutomationTabInfo[]`: the workers with an open tab, to rebuild the state after a reload.
  `frontend_ready()`: session restored and listeners registered; the automation timer starts from here
  (see DESIGN.MD, "Startup"). `set_workspace_archived(workspace_id, archived)` (workspace): archived =
  frozen, the board starts no tasks and the `running` ones return to `queued` (see "Lifecycle").
  `set_workspace_location` (workspace) changes the folder and is refused while a task is `running` or
  still has a worktree (`board::relocation_blockers`): the worktree path points at the old folder (see
  DESIGN.MD, `workspaces/`).
- Events: `board-update` (BoardView), `automation-update` (worker tab state), `automation-spawn` (opens
  the worker's tab: no more `role`, empty `parent_tab_id`), `schedule-state`, `e2e-update` `{
  workspace_id, repo, run: E2eRun }`: the repository's manual run started or finished; `repo` = the
  repository key, `.` = the root; the tasks' runs go through `board-update`), `task-notify` (system
  notification, see below). The `user-request` event no longer exists.
- `task-notify`: `{ workspace_id, task_id, tab_id: string|null, kind: "attention"|"failed"|"question",
  title, body }`; `title` is the task title, `body` the Italian text ("<title> needs attention" /
  "<title> failed") and `tab_id` the worker's tab if it still exists. The frontend shows the system
  notification (as for the other notifications, only when the window isn't in the foreground).
- Note: no hook says the user has answered. `pty_write` alerts the backend when Enter is pressed in a
  `needs_input`/`idle` worker's terminal and the worker returns to `running`; in `awaiting_answer`
  Enter resumes the worker and closes the question without text.
- `task-notify.kind` is `attention`, `failed`, or `question` ("<title> has a question", when the worker
  starts waiting for the answer).

## UI

Reference: the mockup. App palette (`src/index.css`): grey `muted-foreground` = To do, amber
`status-running` = In progress, orange `status-attention` + triangle icon = Needs attention, green
`status-finished` = Done, red `destructive` = Failed, blue `primary` only for what the user decides:
worker actions, proposals, and questions ("Awaiting an answer"). Texts in Italian.

### Task panel (next to the terminals)

- In a workspace's view, to the left of the terminal grid (under the workspace tab bar). **Always
  present**, collapsible to a 48 px bar with only the counters (proposals, in progress, attention,
  queued, failed); collapsed/expanded state remembered per workspace (`localStorage`, with try/catch).
- **Tabs and width.** The header is a tab bar (`role=tablist`, left/right arrows, Home and End): today
  only **Task** exists, with an orange badge with the number of "Needs you" entries (visible also from
  another tab). A new tab registers in `components/tasks/panelTabRegistry.ts` (`EXTRA_PANEL_TABS`):
  active tab and width are remembered by themselves. The panel is **narrow** (300 px) or **wide**
  (`min(640px, 45vw)`: the terminal grid narrows but stays visible); the ↔ button of the header and
  `Esc` (with focus in the panel) return to narrow. Active tab per workspace and width per (workspace,
  tab) are in `localStorage` (`lib/taskPanelView.ts`); the Task tab starts narrow. The Global view has
  no tabs.
- Header: tabs, queue pause/resume, "Open Tasks Manager" (Ctrl+Shift+B), ↔, collapse. With the queue
  paused: "Queue paused…" banner; with the window closed: "Outside the time window".
- **Summary** at the top of the Task tab (`lib/taskSummary.ts`): in progress (x/max if delivery is
  parallel), queued, proposals, done today; each counter scrolls to its section.
- Sections: **Needs you** (only if non-empty; replaces "Proposals" and "Failed"), in order: task and
  settings proposals (the "Settings proposal" card, see "Settings proposals"), tasks waiting for the
  user (worker question, then attention), and failed tasks (reason, "Blocks: …" with the queued tasks
  it blocks, Retry). The entry is computed by `needsYou` (`src/lib/needsYou.ts`).
  - **Proposals**: every task has its checkbox (all checked) and ▸ to read its spec excerpt inline
    ("open all" leads to the Tasks Manager); "Discard all" and "Accept N of M" (with N = M, "Accept").
    Checking or unchecking follows the proposal's internal dependencies (`lib/proposalSelection.ts`);
    partial acceptance calls `proposal_decide` with `task_ids`.
  - **Attention / question**: type (permission, question, waiting), bot, title, the text the view
    exposes (the worker question, otherwise the last report: a permission's command isn't in `TaskView`)
    and "Go to terminal".
  Then **In progress N/M** (card: bot name · model, title, state and elapsed time, worktree branch as a
  chip; click → focuses the worker's tab in the grid; tasks with attention also appear in "Needs you")
  and **Queued N** (numbered, drag handle to reorder, "waiting for X" if it awaits dependencies,
  "blocked by X" if one failed; click → detail; on hover or with focus the quick actions "to top",
  "open", "delete" with inline confirmation, according to `allowed_actions`). Finally **Recently done**
  (collapsible): the last 3 tasks done in the last 7 days, with the delivery outcome ("merged",
  "pushed", "commit", or "PR #n" with the link). Footer: "+ New task" and "Task Intake" (opens the
  first enabled Bot with the `task-intake` skill).
- Collapsed bar: the same counters as before. The Global view doesn't change.
- From empty: "No tasks" + "Open Task Intake" button.
- Worker tabs stay in the terminal grid as today (AUTO badge).
- **Global view**: the panel groups by workspace (only those with active tasks or proposals): workspace
  header with summary, in-progress cards, a "Next: …" row. Accept/Discard and Task Intake only inside
  the workspace.

### Sidebar

The workspace card's "Board" button becomes **Tasks**, with the counters (in progress in amber · queued);
it opens the Tasks Manager.

### Tasks Manager (formerly Board)

Covers the workspace's pane area (the terminals stay mounted: the DOM rule in `App.tsx`). Bar: "←
Terminals", title "Tasks" + "workspace name · delivery: <mode>", view selector **Kanban** (default) |
**List** | **Dependencies**, search (always visible, `/` focuses it), Worker stepper (only in parallel
mode; otherwise the text "1 per repository"), Pause, "+ New task", "Task Intake". Pending proposals
appear at the top.

- **Kanban**: columns To accept ("Da accettare", first on the left, only if there are pending task
  proposals), To do (starting order), In progress, Done (last 7 days + "See all done in the List"),
  Failed (only if non-empty). To accept shows one `ProposalCard` per proposal, oldest first, decided in
  place (accept all or some tasks, accept on standby, discard), with each full spec closed until opened;
  its count is the number of proposed tasks. With a repo or kind filter a proposal appears, always whole,
  if at least one of its tasks matches. Settings and Project proposals aren't in it, and it neither
  accepts drops nor has draggable cards. Task card: title (2 lines), meta (repo if multi-repo, model,
  time/outcome), "waiting for X" or "blocked by X", failure reason, "Needs attention". Drag: reorder in
  To do (`task_move`), Failed → To do = Retry; during the drag To accept, In progress and Done
  dim (they don't accept drops). Search filters the cards.
- **List**: full-text search (title, spec, outcome, id), status chips with multi-select and counts, repo
  filter only in multi-repo, "Clear filters", empty state. Columns: Status, Title (+ subtitle: outcome
  or reason), Model, Updated (default sort, desc), Duration. Filters remembered per workspace. Footer
  "N of M tasks".
- **Dependencies**: the current React Flow graph, cleaned up (nodes with the 5 states).
- **Detail** (docked right side panel, the same for all views and also opened from the Task panel):
  state, id, title, actions per state (To do: Edit, To top of queue, Delete; In progress: Open terminal,
  Stop; Done: Open PR if there's a `pr_url`; Failed: Retry, Open terminal if the tab exists, Delete). If
  the task has undone dependents, Delete asks for an inline confirmation listing them and the "Delete
  all" button performs `delete_cascade`; if a dependent is running the button is disabled and the
  tooltip asks to stop it first), outcome (summary, commit, PR link, tests with outcome), note, **spec
  rendered in markdown** (without new dependencies: a minimal renderer for headings, lists, inline
  code/blocks, bold, links), dependencies, model, repo, duration. Edit (only To do/Failed): title,
  text, dependencies, model.
- **New task** (dialog): title, spec (textarea), dependencies (multi-select among undone tasks), model
  (workspace default), repo (only multi-repo). Hint: "For a complete spec use Task Intake".

### Settings

- Workspace → **Delivery** (a new section in the Worker page or its own page): mode (4 options with one
  line of explanation each), "Parallel workers (worktrees)" only for PR/local merge, merge method only
  for PR, prerequisite warning (`gh` authenticated for PR; for local merge the checkout must be on the
  base).
- General → **Integrations**: one card per registered integration (enabled, default, declared
  capabilities, state and actions per environment). Disabling asks for confirmation listing the open
  terminals and queued tasks that use that agent.
- Workspace → **Worker**: "Worker agent" (Inherit the global default, or an enabled integration with
  automation; a warning if the saved agent is no longer usable), then, for the chosen agent, "Worker
  model" (suggestions from the agent's catalogue) and the allow/deny rules in its syntax
  (`worker_agents`). Tauri commands: `set_workspace_agent`, `set_worker_model`,
  `set_worker_permission_rules`.
- Task (creation and edit forms, panel, and Tasks Manager): **Agent** field with the enabled agents that
  declare automation, preselected the workspace's; the model suggestions follow the agent and a model
  not recommended by the new agent is cleared. The agent badge appears on Kanban cards, rows,
  in-progress cards, detail, and proposals (always on proposals; elsewhere only with more enabled
  integrations or if the agent differs from the workspace's); the list is filtered by agent (filter
  remembered per workspace). A queued task with `agent_unavailable` shows "Waiting: <agent> is not ready
  in <environment>" (or "is disabled") with **Change agent** and **Open Integrations**.
- Workspace → **Repository**, per repository: "E2E tests" section (command, JUnit path, timeout in
  minutes; all empty = no E2E) with a help text: the E2E tests are optional, the app runs the command in
  the task's folder and reads the JUnit, the dev server's port arrives in `CLI_COMPANION_E2E_PORT`, the
  block applies only to E2E-flagged tasks. In settings proposals the card shows `e2e` before and after,
  as a sensitive field.
- Workspace → "Respect the time windows" (the `use_schedule` toggle); General → Time windows unchanged
  (without references to the orchestrator).
- Removed: Orchestrator page, Workflow page, "worktree setup command" field.

## Review UI

`review` tasks are recognised by the **Review** badge in Kanban, List, queue and in-progress cards of the
panel, graph node, detail, and a proposal's rows. A `done` review shows the verdict: **Verified**
(`passed`) or **Problems found** (`issues`, warning colour: the task didn't fail); with `issues` the
detail lists the `findings` above the summary. Tasks queued by a reviewer carry the **Fix of <review>**
marker (`origin`; Kanban, List, and detail, `FixOriginBadge`). A proposal with `source_task` (the
reviewer no longer makes them: its fixes enter the queue right away) is titled "Proposal from the
reviewer" and shows the source task (title, or id if it's no longer in the board); without it, it stays
"Proposal from Task Intake". The "New task" form and the edit (only where the task is editable) have
the "Review task" option (`kind: "review"`): without at least one dependency the form blocks saving,
like the backend. Logic in `src/lib/review.ts`.

## E2E UI

Pure logic in `src/lib/e2e.ts`: there's no outcome logic in the frontend, the labels only translate the
state that arrives from the backend (`E2eRun.status`, `totals`).

- **Flag in the forms.** "New task" and edit have the "Requires E2E" checkbox (`e2e`). It's active only
  if the chosen repository has `e2e` configured (`Workspace.repos`); otherwise it's disabled and
  explains to configure them in Settings → Repository. Changing repository to one without E2E turns the
  flag off; an already-on flag stays visible and can be removed even if the configuration is gone.
- **Badge** (style of the review badges): "E2E required" (flagged task, never run), then the outcome of
  the last run (`Task.e2e_run`, otherwise `report.e2e`): "E2E 12/12" green, "E2E 2 failed" red, "E2E in
  progress", "E2E error" red. On Kanban cards, List rows, in-progress cards of the panel, and detail; a
  proposal's specs show only "E2E required".
- **Task detail.** "E2E tests (verified by the app)" section: outcome, totals, duration, commit, failed
  tests with the message, error and output tail; "Open report" (`e2e_open_report`) opens the run's
  JUnit, disabled while it's in progress.
- **Repository page.** For repositories with `e2e` configured, "Run E2E" (`e2e_run_repo`) with
  in-progress state, last result, failed tests, and "Open report"; it updates with the `e2e-update`
  event.
