# Project

The **Project** is an optional organisational layer above a workspace's task queue: a **roadmap**
made of **milestones**, the **goals**, a **backlog** (bugs, features, debt, ideas), the recorded
**decisions**, and a **history** of events. It keeps a long-term view of the project without
scattering tracking files in the repository: everything lives in the app's data.

It is **purely organisational**: the scheduler, queue, branches, worktrees, and delivery don't know
it and don't change. The v0.26 "goals", removed in v0.28 (commit `387a201`), were instead tied to
execution (`goal/` branches, `deliver` tasks, round-based correction): that's the precedent not to
repeat.

The code lives in `src-tauri/src/project.rs` and `src-tauri/src/project/`; the wiring with the board
and the MCP tools in `src-tauri/src/automation/project.rs`. Dependencies and place in the module map
are in [DESIGN.MD](DESIGN.MD), "`project/`". This document describes the backend: model, rules,
persistence, proposals, commands and event, the two MCP tools, the link between goals and tasks, the
task flow that updates the project by itself, the Project Manager Bot that manages it in
conversation with the user, and the in-app interface.

## Switch

`project_enabled` in the workspace (`workspaces.json`), **off by default** and written only when on.
It's changed with the `set_project_enabled(id, value)` command, which returns the updated
`Workspace`.

With the Project **off**:

- no file is created;
- `project_get` works (it reads the already-saved file, if any) and creates nothing;
- mutations (`project_proposal_decide`, `project_backlog_add`, `project_backlog_close`, and
  registering a proposal) are refused: "the Project is disabled for this workspace: enable it in the
  workspace settings";
- the MCP tools `get_project` and `propose_project_changes` and the tasks' `goal` field don't
  appear: the tool list, schemas, and instructions stay as always (see "MCP tools");
- task completion writes nothing to the project and `get_task` doesn't carry the `goal` block (see
  "The task flow");
- no existing behaviour changes.

Turning it off **doesn't delete** the already-saved data: turning it back on finds it again.

## Model

The hierarchy is roadmap → milestone → goals → tasks, and **every level is optional**: a goal can
have no milestone, a project can have no roadmap. A task links to a goal with its `goal` field (see
"Tasks' goal").

### Ids

Ids are chosen by whoever proposes them, with the same rule as tasks: `^[a-z0-9][a-z0-9-]{0,39}$`,
unique **per type** (a milestone and a goal can both be called `auth`). They're needed so a single
proposal can create a goal and reference it in the next operation. A backlog item added from the UI
receives an id derived from its title (`crash-all-avvio`, then `crash-all-avvio-2`…). Proposals have
app-generated ids (`pp-<milliseconds>-<n>`).

### Milestone

`id`, `title`, `description`, optional `target_date` (`YYYY-MM-DD`, a date that exists), `state`. The
position in the roadmap is the list order: a new milestone goes at the end, `reorder_roadmap`
changes the order.

States: `draft` (draft, the starting point) → `frozen` (frozen) → `done`. The allowed transitions
are:

| From | To | Meaning |
|---|---|---|
| `draft` | `frozen` | freeze: scope and date become a commitment |
| `frozen` | `draft` | unfreeze: releases the commitment, so it's a replan (see below) |
| `draft` or `frozen` | `done` | close |

Any other change (e.g. from `done`, or to the same state) is refused.

### Goal

`id`, `title`, `description`, optional `milestone`, `state`: `open` (starting) | `done` | `dropped`,
`completions`: the linked tasks concluded `done`, recorded by the app (`task_id`, `title`, `summary`
of the report, `at`; see "The task flow").

A goal **is not removed** if something references it: a linked board task, a recorded completion, a
backlog item promoted into it, or a linked decision. In that case it's taken to `dropped`. The rule
lives in a single place (`ensure_removable` in `project/apply/goals.rs`).

### Backlog item

`id`, `kind`: `bug` | `feature` | `debt` | `idea`, `title`, `body`, optional `goal` (the goal it was
promoted into), `state`: `inbox` (just arrived, starting) | `backlog` (accepted) | `closed`,
`source` (who brought it: `{"kind": "user"}`, `{"kind": "task", "id": "<task>"}` or
`{"kind": "pm"}`), `created_at`.

### Decision

`id`, `title`, `context`, `decision`, `alternatives`, `goals` (linked goals), `decided_at` (the
instant it entered the project). It's **immutable**: it's neither modified nor removed; at most it's
marked `superseded_by` another decision, which must exist and be **in force** (not itself
superseded). That way replacements form no cycles. A decision doesn't supersede itself.

### History

Append-only events: `at` (instant), `kind`, a short `text` (the element's title or a reason, at most
200 characters), `refs` (references `{entity, id}`, with `entity` `milestone` | `goal` | `backlog` |
`decision` | `proposal`), and `author`. Every change, whether from an approved proposal or a direct
action, produces its events; discarding a proposal produces `proposal_discarded`. The file keeps the
**last 1000** entries.

Kinds: `milestone_created`, `milestone_updated`, `milestone_frozen`, `milestone_unfrozen`,
`milestone_done`, `milestone_removed`, `roadmap_reordered`, `goal_created`, `goal_updated`,
`goal_removed`, `backlog_created`, `backlog_updated`, `backlog_closed`, `backlog_removed`,
`decision_added`, `decision_superseded`, `replanned`, `proposal_approved`, `proposal_discarded`,
`task_completed`, `task_failed`, `review_issues`. The events of operations carry as author whoever
proposed them; `proposal_approved` and `proposal_discarded` the user; the events of concluded tasks
(see "The task flow") the task (`{"kind": "task", "id": "<task>"}`), with the task title as text and
the goal as reference.

### Limits

| What | Limit |
|---|---|
| Title | 120 characters |
| Description, body, context, decision, alternatives | 10,000 characters |
| Reason of a proposal or a replan | 2,000 characters |
| Milestones / goals / backlog items / decisions | 100 / 500 / 2,000 / 1,000 |
| Goals linked to a decision | 50 |
| Operations in a proposal | 100 |
| Pending proposals | 20 |
| History entries kept | 1,000 |
| Completions kept per goal (the oldest fall out) | 500 |
| Summary of a completion | 1,000 characters |

Texts are saved without leading or trailing spaces; an empty title is refused.

## Frozen milestone and replanning

A **frozen** milestone has scope (the goals it contains) and date as a commitment. An operation that
touches them is allowed only as an **explicit replan**: the `replan: {"reason": "..."}` field on the
operation, with a non-empty reason. Without `replan`, validation refuses it ("milestone m1 is
frozen..."); with `replan` it passes and the history records a `replanned` event with the reason and
the references to the touched frozen milestones and to the changed element.

These touch the commitment:

- `update_milestone` changing `target_date` (even removing it);
- `set_milestone_state` from `frozen` to `draft` (unfreezing);
- `remove_milestone` of a frozen milestone (which, like any milestone, must already be without
  goals);
- `create_goal` inside a frozen milestone;
- `update_goal` moving the goal into or out of a frozen milestone (moving it between two frozen ones
  is a single replan on both);
- `remove_goal` of a goal inside a frozen milestone.

These don't touch it, and want no `replan`: the milestone's title and description, a `target_date`
equal to the current one, a goal's title, description, and state (taking it to `done` or `dropped`
is progress, not scope), closing a milestone (`done`), reordering the roadmap. A `replan` on an
operation that doesn't touch a frozen milestone is refused: history must not record replans that
didn't happen.

A proposal's operations are evaluated in order, each on the state left by the previous ones:
freezing a milestone and then adding a goal to it in the same proposal requires `replan`.

## Proposals

The agent proposes, the user approves, as with settings proposals. A proposal has `id`, `author`,
`reason` (required), the ordered list of `operations`, and `created_at`.

Operations (`{"op": "<name>", ...}`; unknown fields refused):

| Operation | Fields |
|---|---|
| `create_milestone` | `id`, `title`, `description?`, `target_date?` |
| `update_milestone` | `id`, `set: {title?, description?, target_date?}`, `replan?` |
| `set_milestone_state` | `id`, `state` (`draft` \| `frozen` \| `done`), `replan?` |
| `reorder_roadmap` | `order`: all the milestone ids, each once |
| `remove_milestone` | `id`, `replan?` |
| `create_goal` | `id`, `title`, `description?`, `milestone?`, `replan?` |
| `update_goal` | `id`, `set: {title?, description?, milestone?, state?}`, `replan?` |
| `remove_goal` | `id`, `replan?` |
| `create_backlog_item` | `id`, `kind`, `title`, `body?`, `goal?`, `state?` (default `inbox`) |
| `update_backlog_item` | `id`, `set: {kind?, title?, body?, goal?, state?}` |
| `remove_backlog_item` | `id` |
| `add_decision` | `id`, `title`, `context?`, `decision`, `alternatives?`, `goals?` |
| `supersede_decision` | `id`, `by` |

In patches (`set`) only the present fields change; `null` clears optional fields (`target_date`,
`milestone`, `goal`); an empty patch is refused. Taking a backlog item to `closed` produces
`backlog_closed`. Decisions are not removed.

Rules:

- **A single pure function** applies the operations: `apply_ops` (`project/apply.rs`). It works on a
  copy and returns the copy with the events; the same function validates (the result is discarded)
  and applies (it's kept).
- **All or nothing**: at the first error nothing changes. The error names the operation:
  `operations[2]: goal not found: g9`.
- **Validation at creation and at approval**: a proposal is registered only if it's valid on the
  state of that moment and, at approval, it's revalidated on the current state (like
  `proposal_decide` for tasks). If meanwhile something changed (an id now taken, a milestone
  frozen), approval is refused with the error and the proposal stays pending: the user can discard
  it.
- **Replacement**: a pending proposal can be replaced by a new one (`replaces`, for the MCP tool).
  The new one validates like any other, takes the old one's position, and doesn't count toward the
  20-pending cap; if it's invalid the old one remains.
- Approving applies the operations, removes the proposal, and writes the operation events plus
  `proposal_approved`; discarding removes the proposal and writes only `proposal_discarded`.

## Tasks' goal

A board task can carry the optional **`goal`** field: the id of the goal it contributes to. It's only
organisational: scheduler, worktree, and delivery don't look at it. It's written in `propose_tasks`,
`update_proposal`, and `update_task` (and in any other path that reads a task spec, `parse_spec`);
`null` in a change removes it.

Rules (`automation/project.rs`, `check_task_goals`; the goal's rule is `Project::check_task_goal` in
`project/links.rs`):

- the goal **exists and is `open`**; otherwise `task 'a': goal not found: g9` or
  `task 'a': goal g2 is not open: link tasks only to open goals`;
- with the Project **off**, a set `goal` is refused (`task 'a': cannot link goal g1: the Project is
  disabled for this workspace: ...`);
- it's **revalidated at acceptance** of a task proposal: if meanwhile the goal was closed or removed,
  acceptance is refused and the proposal stays pending;
- a task change that **doesn't change** the goal doesn't revalidate it: a task stays linked to a goal
  that later closes;
- a task without `goal` doesn't read the Project: whoever doesn't use it pays nothing.

The project receives the linked tasks as `TaskLinks` (`project/links.rs`: id, title, state, summary
of the last report, goal): they're the tasks **present in the board**. They're used by the
`get_project` progress and by a goal's removal rule, both at proposal registration and at approval.

A goal's **progress** (`{done, total}`, `TaskLinks::progress`) is:

- `done`: the completions recorded in the goal (see "The task flow");
- `total`: `done` plus the linked board tasks not yet concluded (`queued` or `running`) and not
  already recorded.

Archived tasks leave the board, but their completion stays in the goal: progress survives
archiving. A `failed` task doesn't count until it restarts; a `done` task not recorded (concluded
with the Project off) doesn't count. A milestone's progress is the sum of its goals' progress. At
approval from the UI (`project_proposal_decide`) they're provided by a source registered by `lib.rs`
(`project::set_task_source(automation::goal_tasks)`), because `project` doesn't depend on
`automation`; the MCP tools read them from the board and pass them in the `ProposalRequest`.

On the board file, `goal` is a task field (and of the spec in proposals), written only when present.
The schema stays 4: step 3 → 4 still removes the old v0.26 goals' `goal` from schema-3 files, while
a board already at schema 4 keeps the new field.

## MCP tools

Two tools, only for the normal session (`Role::Session`) and **only with the Project enabled** in
the tab's workspace: `whoami` declares it with `project: true` (absent when off) and the MCP server
shows them only then, along with the tasks' `goal` field in `propose_tasks` and `update_task` and
one more sentence in the instructions. Workers, reviewers, and planners never see them. In the role
table they're methods with the `Gate::Project` switch (`automation/roles.rs`); called with the
Project off they answer "the Project is disabled for this workspace: the user can enable it in the
workspace settings". The switch is read at MCP server startup: after changing it, the tools appear
in the sessions opened from then on.

### `get_project`

Read-only (`project/agent_view.rs`). Without arguments it returns a compact **snapshot**:

| Field | Contents |
|---|---|
| `enabled` | the switch |
| `roadmap` | the milestones in order: `id`, `title`, `state`, `target_date?`, `tasks` (the progress of its goals, see "Tasks' goal") and `goals` (`id`, `title`, `state`, `tasks`) |
| `goals_without_milestone` | the **open** goals outside the roadmap |
| `backlog` | inbox first, then the accepted backlog (`id`, `kind`, `title`, `state`, `goal?`); closed ones are omitted; at most 100, the others counted in `backlog_not_shown` |
| `decisions` | the last 10: `id`, `title`, `decision` (at most 300 characters), `superseded_by?` |
| `history` | the last 20 events: `at`, `kind`, `text`, `by` (`user`, `pm`, `task:<id>`), `refs` (`goal:g1`...) |
| `pending_proposals` | `id`, `by`, `reason` (at most 300 characters), number of `operations` |

Descriptions and bodies aren't there: they're in the detail. With `id` it returns the full
**detail** of the elements with that id, one per type (ids are unique per type): `milestone`
(fields, `position`, goals, progress, tasks linked to its goals), `goal` (fields, `completions`
included, progress, `linked_tasks` from the board with id, title, state, and summary, promoted
backlog, linked decisions), `backlog_item`, `decision`; each with the last 20 events of its history.
A non-existent id is an error.

### `propose_project_changes`

Arguments: `reason` (required), `ops` (the operations of the table above, at most 100), and optional
`replaces` (the id of a pending project proposal to replace). The operation schema is the flat union
of their fields, with the names taken from `ProjectOp::NAMES` (a test compares them with the type);
the server reads them one by one with the `ProjectOp` type (`operations[i]: unknown field ...`) and
validates them all-or-nothing with `apply_ops`. It returns `{proposal, status: "pending"}`: the user
decides in the app and the agent doesn't wait. A session's proposals carry the author `pm`.

## The task flow

The project stays updated **without anyone having to remember it**: at a task's conclusion it's the
app, not the agent, that carries its outcome into the project. It applies only with the Project
**enabled**; when off nothing changes.

Every conclusion passes through here: `complete_task` (`completed` or `failed`), every other
transition to `failed` ("Stop", failed start, worker exited), and "Mark as done" on a failed task
(`TaskAction::MarkDone`, from the board). The automation registry enqueues `Effect::ProjectOutcome`
with the task (id, title, `goal`, outcome, summary, and `follow_ups` of the report); the effect is
applied outside the lock, on a host thread, with `Host::record_task_outcome` →
`project::commands::record_task_outcome`, which goes through the persistence of every other change
and emits `project-update`. A task without `goal` and without `follow_ups` produces nothing. The
domain is the pure function `Project::record_task_outcome` (`project/outcomes.rs`):

| Task outcome | With `goal` | Report `follow_ups` |
|---|---|---|
| `done` | completion in the goal (`task_id`, `title`, shortened `summary`, `at`) and a `task_completed` event | ideas in the inbox |
| `done` of a review with verdict `issues` | only the `review_issues` event | ideas in the inbox |
| `failed` | only the `task_failed` event | ideas in the inbox (if there's a report) |
| `failed` then marked as done | like `done`, with the failed attempt's report summary (empty if there is none) | none: the report is the failure's, which already carried them |

- **Completions**: a task counts once (restarted and concluded again, the new completion replaces the
  old); they're recorded even on a goal closed meanwhile. If the goal was removed the completion is
  skipped (in the log).
- **Follow-ups**: each entry becomes a backlog item in `inbox`, `kind` `idea`, `source` the task, id
  derived from the title. The title is the text on one line, shortened to 120 characters (in that
  case the full text goes into the body). **No duplicates**: if a non-closed item already has the
  same normalised title (lowercased, spaces compacted), the entry isn't added. It also applies to
  tasks without `goal`. They go through `apply_one`, hence through the rules and events
  (`backlog_created`) of every other addition; with the backlog full the entry is skipped (in the
  log).
- **Errors**: a project write that fails (disk, unreadable file, Project disabled meanwhile) goes to
  the log and nothing more. It doesn't block or fail the task's completion, delivery, or cleanup;
  scheduler, queue, branches, and worktrees are unaffected.

### The `goal` block of `get_task`

To the worker of a task with `goal` (of any kind: work, review, planning), with the Project enabled,
`get_task` adds the `goal` block (`project/goal_brief.rs`, keys in English because a model reads
it):

| Field | Contents |
|---|---|
| `id`, `title`, `description` | the goal |
| `milestone` | `title` and `target_date` (if any) of its milestone; absent if the goal is outside the roadmap |
| `decisions` | the decisions linked to the goal and not superseded (`title`, `decision`, at most 2,000 characters), the 20 most recent |

The block is omitted without `goal`, with the Project off, or if the goal no longer exists. It's
composed by `automation/project.rs` (`add_goal_brief`) outside the registry lock: `board`, which
builds the rest of the response, doesn't depend on the project. An unreadable project doesn't stop
the worker: the block is missing and the error goes to the log.

## Project Manager Bot

The default **Project Manager** Bot (`project-manager`) is the agent the user talks to for managing
the project over the long term. It's an **extra help, not a required process**: you can not use it
at all, and whoever uses it can limit themselves to the backlog or the goals without a roadmap.

| Field | Value |
|---|---|
| Name | Project Manager |
| `kinds` | `[]`: interactive only, never for an automatic task |
| Model, effort | `strong` tier, `high` |
| Skill | `project-manager` (`src-tauri/src/agents/presets/project-manager.md`, in English) |
| On at creation | yes |

It reaches users with a `bots.json` already saved by migration step 7 → 8 (`add_project_manager_bot`):
once, at the end of the list, "Project Manager 2" if the name is taken; a deleted Bot doesn't come
back (see [BOARD.MD](BOARD.MD), "Default Bots"). No new MCP tool: it uses those of a normal session.

**How to use it.** Enable the Project in the workspace settings, then open a Project Manager Bot tab
(like any interactive Bot) and talk to it. The Bot:

- at the start of every conversation reads `get_project`, `list_tasks`, and
  `get_workspace_settings`, and explores the repository read-only when needed;
- gives the **picture of the situation**: milestone progress and delays against the dates, stalled
  goals, inbox to triage, latest things done, pending proposals;
- **triages the inbox** (including the ideas arrived from task `follow_ups`): promotes to a goal
  (the closed item carries the `goal`), moves to the backlog, closes duplicates;
- plans **roadmap, milestones, and goals**, freezes a milestone only when the user commits to scope
  and date, and replans a frozen milestone only with `replan` and a reason told to the user first;
- records the **decisions** taken with the user (immutable: a new one replaces the old);
- turns a **ready goal into tasks** with `propose_tasks` and `goal`, using the same method as the
  `task-intake` skill (spec, Bot and model choice, sizing, review, E2E scenarios). The goal must
  already exist and be open: a goal still in a pending proposal receives no tasks.

Rules: it doesn't implement and doesn't merge; it only proposes (project changes are approved in the
app, tasks in the Task panel); it's passive, doesn't wait or poll; it groups changes into a single
`propose_project_changes` when it can and corrects a pending proposal with `replaces`; it **never
creates tracking files** (roadmap, notes, known issues, handoff) in the repository, because
everything lives in the Project; it doesn't impose milestones, dates, or decisions the user doesn't
want.

With the Project **off** the Bot has no Project tools: it explains that the Project is enabled from
the workspace settings (the tools appear in the sessions opened after) and stops.

**Task Intake and the Project.** With the Project enabled, Intake reads `get_project` at the start
and sets `goal` on tasks when the request clearly belongs to an open goal; for planning, backlog,
and decisions it points to the Project Manager and doesn't use `propose_project_changes`. With the
Project off, Intake works as always.

## Direct user actions

Without a proposal, from the UI:

- **add a backlog item** (`project_backlog_add`): in `inbox`, source `user`, id derived from the
  title;
- **close an item** (`project_backlog_close`): goes to `closed`; an already-closed one stays as is,
  without a new event;
- **approve or discard a proposal** (`project_proposal_decide`).

The first two go through the same function as proposals (`apply_one`, a single operation), hence
through the same rules and events.

## Commands and event

| Command | Arguments | Result |
|---|---|---|
| `project_get` | `workspace_id` | `ProjectView` (even with the Project off) |
| `project_proposal_decide` | `workspace_id`, `proposal_id`, `accept` | `ProjectView` |
| `project_backlog_add` | `workspace_id`, `kind`, `title`, `body` | `ProjectView` |
| `project_backlog_close` | `workspace_id`, `item_id` | `ProjectView` |
| `set_project_enabled` | `id`, `value` | `Workspace` |

`ProjectView` is the project (`milestones`, `goals`, `backlog`, `decisions`, `proposals`, `history`,
`updated_at`) with `workspace_id` and `enabled`. The **`project-update`** event (payload
`ProjectView`) fires on every change; a call that changes nothing doesn't save and doesn't emit.

For the MCP tools there are the internal functions `project::commands::load(app, workspace_id)` (the
project as it is, even off) and `project::commands::submit_proposal(app, workspace_id,
ProposalRequest { author, reason, operations, replaces, links })`: registers or replaces a proposal
and returns its id. Errors are a `ProjectError`: `message_en()` for the model, `message_it()` for the
UI. For automation there's also `project::commands::record_task_outcome(app, workspace_id,
&TaskOutcome)`, the outcome of a concluded task (see "The task flow"). Automation reaches them via
the `Host` trait (`project`, `submit_project_proposal`, `record_task_outcome`).

Validation errors are `validate::ValidationError` with both texts: Italian in the UI, English for
the model.

## Interface

Only with the Project **enabled** in the workspace. When off nothing appears: no view, no goal chip,
no "Needs you" entry, the project isn't even read; the interface is identical to the one without
Project.

**Switch.** Workspace settings › Worker, under "Respect the time windows": the "Project" checkbox
with a line explaining what it's for and that it's optional. It calls `set_project_enabled`.

**Project view.** In the Tasks Manager, next to Kanban, List, and Dependencies (with a counter of
pending proposals), the choice is remembered per workspace; if it was the remembered view and the
Project turns off, the manager falls back to Kanban. Task search isn't in this view. Sections:

- **Project proposals**, at the top, only if any: reason, author, operations in readable form (the
  first five, then "Show all") and **Approve** / **Discard** (`project_proposal_decide`). A proposal
  that **replans** a frozen milestone (an operation with `replan`) is highlighted with a warning and,
  next to each affected operation, the reason. If approval fails revalidation, the error stays in the
  card and the proposal stays pending.
- **Roadmap**: the milestones in project order, with state (Draft / Frozen / Closed), target date,
  and, if the date passed and the milestone isn't closed, "N days late"; under each, its goals with a
  progress bar (`done/total tasks`) and, at the bottom, the "Goals without milestone" group. A goal's
  progress uses the "Tasks' goal" rule (recorded completions plus linked tasks still queued or
  running), computed by the UI with the board's tasks; a milestone's is the sum of its goals.
- **Backlog**: a type filter (All, Bug, Feature, Debt, Idea), the **inbox** to triage with the count,
  then the accepted items; closed items don't appear. Each row shows type, title, text, **origin**
  (User, `Task <id>` clickable if the task is still on the board, Project Manager), when it arrived,
  and the goal it was promoted into. **Add** (title, type, text: `project_backlog_add`, born in the
  inbox) and **Close** (`project_backlog_close`).
- **Decisions**: from the most recent, with date and context, and "Decision and alternatives"
  collapsible; a superseded one is dimmed and points to the decision that replaces it.
- **History**: the last 50 events, from the most recent, with kind, text, author (a task is
  clickable), and when.

**States.** Loading, error (with "Retry"), and, for an enabled project with nothing in it, an
**empty state** that explains that the Project Manager builds roadmap and backlog by talking with
the user and has a button that opens a new tab of the first enabled Bot with the `project-manager`
skill (without such a Bot it warns, like Task Intake).

**Goal chip.** A task with `goal` shows, on the Kanban card, the List row, and the detail, a chip
with the goal's title (the id if not found). Clicking opens the Project view and brings the goal
into view, highlighting it briefly. In cards and rows, which are already buttons, the chip is a link
(`role="link"`) reachable by keyboard (Enter or Space) that doesn't trigger task selection.

**Needs you.** Pending project proposals also appear in the Task panel's "NEEDS YOU" section (and its
counter), after the task and settings ones, with the same card and the same buttons.

**Live update.** A single `project-update` event handler writes into a per-workspace store: the view,
the counter, the "Needs you" entries, and the chips read from it. A project older than the known one
(`updated_at`) doesn't replace it, so a command's late response doesn't erase a more recent change.

**What it doesn't do.** From the UI you can't modify roadmap, milestones, goals, or decisions: that
goes through the Project Manager and the proposals. You can only add and close backlog items and
decide proposals.

The pure logic (progress, roadmap grouping, lateness, backlog filter, decisions, history, operation
texts) is in `src/lib/project.ts` and `src/lib/projectOps.ts`; the components in
`src/components/project/`. See also [DESIGN.MD](DESIGN.MD), "Frontend".

## Persistence

`<app_data>/projects/<workspace_id>.json`, separate from the board, in the `store/` envelope
(`{schema_version, data}`, schema 1 with `adopt_envelope`, atomic writes, backups of corrupt files;
see DESIGN.MD, "`store/`"). The file is born only at the first save: with the Project off, or on but
never modified, it doesn't exist.

In memory the projects live in `ProjectState` (`project/state.rs`): a project is read the first time
it's needed and stays loaded with its `JsonFile`, which remembers whether the file couldn't be read
(and therefore must not be overwritten). A change applies to a copy, saves, and only then publishes;
a project's changes are serialised and readers don't wait on I/O.

On **workspace removal** its file is deleted, like its board (`project::forget_workspace`, called by
`remove_workspace`).
