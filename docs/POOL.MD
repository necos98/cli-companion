# Default pool: secretaries, Bots, and skills

> **Secretaries and Agents HUB removed in 0.32.** Agents HUB, secretaries, and connectors are gone (see
> [design/piano-ui-essenziale.html](design/piano-ui-essenziale.html)). The parts of this analysis about
> Bots and skills remain valid. The ones about secretaries are historical: §1.2, the flow of §1.5, §3,
> the "Secretary" column of §6, T5, T6, and decisions D3, D7, and D8. They describe how one entered the
> flow up to 0.31, when only a secretary opened `plan` tasks. From 0.32 the work starts from an
> interactive session (Task Intake, Project Manager); choosing the `plan` kind in the New task dialog
> arrives with phase 3 of the plan. The proposal is decided in the app; a worker's question (`ask_user`)
> is answered in its session.

Analysis (no code change) of the **default pool** that cli-companion should offer out of the box to an
**average, non-technical user** who uses Agents HUB and workers to develop and manage a project. It
covers the whole path: the request written in chat to a secretary, the routing toward a task, the
choice of the Bot that runs it, the skill the Bot loads, the model, and the effort. The current state
is that of the code at the time of the analysis (branch `main`, commit `fe7acec`); every claim has the
file reference it comes from. The points that couldn't be verified in the code at the start were
verified afterwards (`pool-verify-unknowns`).

Related documents: [BOARD.MD](BOARD.MD) (tasks, kind, Bot, plugin skills, review and planning),
[DESIGN.MD](DESIGN.MD) (module map).

Convention: the texts the model will read (secretary prompts, the Bots' `task`, SKILL.md) are cited as a
draft **in English**; everything else is in Italian.

> **Adoption status.** Decisions D1–D9 (§8) are taken: the user adopted **all the recommendations**. D1
> (a) "Answer" outcome of `plan` tasks + dedicated Bots; D2 (a) `Standard` + `low` effort now, `Light`
> tier (T10) to re-evaluate after use; D3 (a) opt-in Operator; D4 (b) a step that updates the `task` only
> if identical to the old preset; D5 (a) risky Bots seeded off; D6 (a) no separate "feature" Bot; D7 (a)
> no dedicated question secretary, extended Coordinator; D8 (b) "updated version" warning; D9 (b) only
> `code-answer` and `bug-fix` in the first release. The **must** block is delivered: T2 (skill
> `code-answer`, `bug-fix`), T1 ("Answer" outcome), T3 (Bots `quick-answer`, `bug-fixer`, v4 migration),
> T4 (exclusive `task`, v5 migration), T5 (Coordinator and Analyst, "updated version" warning), T11
> (documentation: [BOARD.MD](BOARD.MD), "Plugin skills and Bots" and "A task's agent and model"). The
> should/could tasks remain (T9, T10): the second stage of T2 delivered `code-research`, `test-qa`,
> `docs-writer`, and `safe-refactor`, the third `git-ops` and `release-prep`, the second stage of T3 the
> `researcher`, `test-writer`, `docs-writer`, and `refactorer` Bots (on, v6 migration of `bots.json`), the
> third the `git-operator` and `release` Bots (off by default with `enabled_by_default`, v7 migration;
> D5). Sections 1–8 remain the original analysis: where the code changed, the linked documentation
> prevails.

---

## 1. Current state

### 1.1 The actors and where they live

| Actor | What it is | Where it's defined | What model it talks with |
|---|---|---|---|
| **Secretary** | a named bot (`@mario`) answering in the HUB threads | `src-tauri/src/hub/settings/presets.rs` (preset), `secretary.rs` (data and tools), `secretaries.rs` (list, seeding) | **a single** OpenAI-compatible endpoint for the whole app (`provider.base_url` + `provider.model`): often a local model (llama-server, Ollama). **Removed in 0.32** |
| **Bot** (agent Bot) | the configuration a coding agent launches with: agent, model, effort, skill, `kinds` | `src-tauri/src/bots/presets.rs`, `bots/agent.rs`, migrations in `bots/migrations.rs` | the workspace's coding agent (Claude Code, OpenCode) with the model resolved by the tier |
| **Plugin skill** | a SKILL.md shipped in the package of every agent that declares `plugin-skills` | `src-tauri/src/agents/presets.rs`, texts in `src-tauri/src/agents/presets/<id>.md` | that of the Bot that loads it |
| **User skill** | global skills created by the user (with Skill Wizard) | `src-tauri/src/user_skills.rs`, MCP tools in `src-tauri/src/automation/skills.rs` | that of the Bot that loads it |
| **Task** | queued work, of a `kind` (`work`, `review`, `plan`) | `src-tauri/src/board/review.rs` (`TaskKind`), plan rules in `board/plan.rs` | snapshot of the Bot's agent, model, effort, and skill at creation (`board/queue.rs`, `check_specs`) |

The secretary **doesn't know the code**: the engine's common rules say so explicitly ("You do not know
the code of the projects and you never decide technical questions", `ENGINE_INSTRUCTIONS` in
`src-tauri/src/hub/engine/context.rs`) and its tools read only board and threads. Everything that
requires reading or changing the code goes through a task run by a coding agent.

### 1.2 Default secretaries (4)

> Historical: the secretaries were removed in 0.32 with the Agents HUB.

`PRESETS: [SecretaryPreset; 4]` in `src-tauri/src/hub/settings/presets.rs`, prompts in
`src-tauri/src/hub/settings/presets/<id>.md`.

| Id | Name | Seeded | Tools | Job |
|---|---|---|---|---|
| `coordinator` | `mario` | yes | `board_status`, `board_overview`, `task_details`, `thread_read`, `post_message`, `open_plan_task`, `decide_proposal`, `relay_answer`, `set_thread_state` | turns a goal into a `plan` task, presents and decides proposals, forwards answers to workers |
| `analyst` | `giulia` | yes | `thread_read`, `post_message`, `open_plan_task` | interviews the user about a vague idea, summarises (Goal / Done when / Constraints / Out of scope), and opens the `plan` after confirmation |
| `reporter` | `luca` | yes | `board_status`, `board_overview`, `task_details`, `thread_read`, `post_message` | project status, read-only |
| `operator` | `ugo` | **no** (opt-in) | read + `task_action`, `board_control`, `request_task_action`, `request_task_update`, `set_thread_state` | acts on the queue on explicit request; irreversible actions and edits go through a confirmation card |

Rules fixed by the `presets.rs` tests: every preset lists tools explicitly (never `SecretaryTool::ALL`),
the seeded presets have no board-changing tools
(`only_the_presets_that_do_not_change_the_board_are_seeded`), the prompts start with "Your job is", are
ASCII and under `SYSTEM_PROMPT_MAX / 4` (2000 characters), and those with `open_plan_task` or
`request_task_update` say how to choose the Bot ("the bots you are given", "kinds") without naming
`general`.

**Seeding** (`secretaries::seed_presets`): happens **only** when the HUB turns on and the secretary list
is empty. Whoever already has secretaries never receives a new preset, and a changed preset prompt
doesn't reach already-saved secretaries until the user uses "Restore default"
(`secretaries::restore_preset`).

### 1.3 Default Bots (8)

`PRESETS: [BotPreset; 8]` in `src-tauri/src/bots/presets.rs`.

| Id | Name | `task` | Model | Effort | Skill | `kinds` |
|---|---|---|---|---|---|---|
| `general` | General | General-purpose coding agent: new features and any change no specialized bot covers. | `Default` (the CLI decides) | — | — | `[work]` |
| `intake` | Intake | Turns requests into queue tasks. | `Tier(Strong)` | high | `task-intake` | `[]` |
| `setup` | Setup | Configures the workspace and the worker rules. | `Tier(Standard)` | medium | `project-setup` | `[]` |
| `skill-wizard` | Skill Wizard | Creates and manages global skills. | `Tier(Standard)` | medium | `skill-wizard` | `[]` |
| `reviewer` | Reviewer | Verifies the integrated result of finished tasks and proposes fixes. | `Tier(Strong)` | high | — | `[review]` |
| `planner` | Planner | Plans changes to the project: explores the repository read-only and proposes queue tasks. | `Tier(Strong)` | high | — | `[plan]` |
| `quick-answer` | Quick Answer | Answers a quick question about the code or its git history, read-only, in a few lines. Changes nothing and proposes nothing. | `Tier(Standard)` | low | `code-answer` | `[plan]` |
| `bug-fixer` | Bug Fixer | Fixes a reported bug: reproduces it, adds a failing regression test, fixes the root cause and verifies. | `Tier(Strong)` | high | `bug-fix` | `[work]` |

Constraints fixed by the tests (`presets_are_well_formed`): no preset uses `ModelChoice::Id` (it must
apply with every agent), non-empty ASCII `task`, existing plugin skill, normalised `kinds`. `general` is
mandatory, not deletable or disableable (`ensure_general`). `bots/validate.rs`: name at most 24
characters (`NAME_MAX_CHARS`), `task` at most 300 (`TASK_MAX_CHARS`). Until 0.31 the Bots' names couldn't
coincide with the secretaries'; the constraint fell with the secretaries.

**Migrations** (`bots.rs`: `[adopt_envelope, add_agent_bots, add_task_kinds, add_answer_and_fix_bots]`,
file at `schema_version` 4): every step is frozen and additive, adds at the end the Bots whose id is
missing, and runs once, so a deleted Bot doesn't come back. Steps 2→3 and 3→4 give a free name
("Reviewer 2", "Quick Answer 2") if the name is already taken among the Bots. Until 0.31, at startup,
`bots::rename_bots_named_like_secretaries` also renamed the Bots bearing a secretary's name; in 0.32 it
was removed with the secretaries.

**Restore**: `agent_bots::restore_preset` brings a Bot's `task`, model, effort, skill, and `kinds` back
to the preset; `agent_bots::restore_presets` recreates the missing presets. A preset added to `PRESETS`
therefore becomes restorable even for whoever deleted it.

### 1.4 Tiers, effort, and agents

- **Only two tiers** (`ModelTier` in `src-tauri/src/agents/contracts/models.rs`): `Standard`
  ("well-defined work") and `Strong` ("design, risky changes, hard bugs"). A tier's model is the **first**
  recommended of that tier (`tier_models` in `src-tauri/src/agents/models.rs`).
  - Claude Code (`agents/claude_code/models.rs`): Standard = the first standard of the list (today the
    mid-tier model), Strong = the flagship model; the small, fast model is also `Standard` but, coming
    later, is **never chosen by a tier**.
  - OpenCode (`agents/opencode/models.rs`): Standard = a "mini" model, Strong = the big model.
  - Consequence: there's **no reachable "cheap/fast" tier** without naming a model, and `ModelChoice::Id`
    is allowed only with a fixed agent (`bots/resolve.rs`, `resolve_model`).
- **Effort**: `Low`, `Medium`, `High`, `XHigh`, `Max` (`agents/contracts/effort.rs`). Claude Code
  accepts all of them (`agents/claude_code/effort.rs`); **OpenCode none** (`effort: None` in
  `agents/opencode/mod.rs`): the effort is discarded with a warning (`resolve_bot`), so on OpenCode a
  Bot's cost and quality depend only on the tier.
- **Skill**: both agents declare `plugin_skills` and `user_skills`; an agent that doesn't declare them
  makes the skill be discarded with a warning (`skill_obstacle` in `bots/resolve.rs`) in an interactive
  tab, while for a task the Bot with an unloadable skill is refused at acceptance ([BOARD.MD](BOARD.MD),
  "A task's agent and model").
- **Worker permissions**: they're the **workspace's** (`worker_permission`,
  `worker_agents[<agent>].allow/deny`, sensitive fields of settings proposals), not the Bot's. A
  "read-only" Bot is so only by instructions (skill or `kind`), **not by enforcement**; the only isolation
  guaranteed by the app is the `plan` task's worktree.

### 1.5 How a task ends up on a Bot

> Historical for the secretaries part: until 0.31 the flow started from a HUB secretary. From the
> planner down the flow remains the same; see the note at the top of the document.

```
user ──@secretary──▶ secretary engine (hub/engine)
                          │ open_plan_task { goal, bot }      ← the SECRETARY chooses among the Bots with `plan`
                          ▼
                       `plan` task (Bot snapshot) ──▶ planner (role "planner", planner_instructions.md)
                          │ propose_tasks [{ bot, model?, kind? }]  ← the PLANNER chooses the tasks' Bots
                          ▼
                       proposal in the thread ──"Reply: yes"──▶ decide_proposal ← the USER decides
                          ▼
                       `work` task (+ goal `review`) ──▶ worker / reviewer
                          │ the review can propose fixes (propose_tasks) ← the REVIEWER chooses
                          ▼
                       events in the thread ──▶ the owning secretary summarises
```

Who decides what:

| Decision | Who | On what basis | Code |
|---|---|---|---|
| Which secretary answers | **the user**, with the `@name` mention | no automatic routing among secretaries | `hub/engine/mentions.rs` |
| Whether to open work | the secretary (only with `open_plan_task`) | the preset prompt | `hub/settings/presets/*.md` |
| Which Bot plans | the secretary | the list of enabled Bots with `plan` in the system prompt, line `- id: name - task` (task cut to 320 characters) | `hub/engine/bot_choice.rs` (`describe`, `check`) |
| How to split the work, which Bot runs each task, tier overrides, review | the planner | `get_workspace_settings.bots` (only enabled and `ready`, `kinds` including the task's kind, then the Bot's `task`) | `src-tauri/src/board/prompts/planner_instructions.md` |
| Whether the work starts | the user (accepts the proposal) | — | `decide_proposal`, `proposal_decide` |
| Effective agent, model, effort, skill | the Bot's **configuration**, resolved on the workspace agent | snapshot at creation | `bots/resolve.rs`, `board/queue.rs` |
| Changing a queued task's Bot | the user, or the Operator with a confirmation card | the Bot's `kinds` | `request_task_update` |
| Role behaviour (worker, reviewer, planner) | **only the task's `kind`** | `Role::of_worker` | `src-tauri/src/automation/roles.rs` |

A Bot with a skill has the worker load it: `get_task` prepends to the instructions "Before starting, load
the skill …; the instructions of this task take precedence over the skill where they conflict."
(`src-tauri/src/board/texts/skill.rs`, `automation/task_skill.rs`, `agents/worker_skill.rs`). A skill
**specialises** the work but can't override the role's and delivery's instructions.

### 1.6 Gaps, overlaps, and risks

1. **Questions have no path.** The only tool that opens work is `open_plan_task`, and the planner has two
   allowed outcomes: a proposal or "Questions for the user:" (`planner_instructions.md`). A question like
   "where is login handled?" or "what changed this week?" today becomes a `strong` / `high` effort
   planning that **can't answer** (or answers violating the instructions) and risks proposing useless
   tasks. It's the most serious gap for the non-technical user, who mostly asks questions. Positive note
   verified: a `plan` concluded without a proposal reports the **whole report** in the thread, split into
   parts if needed (`plan_without_proposal` in `src-tauri/src/hub/events/texts.rs`), so the channel to
   return an answer already exists; only the allowed outcome is missing.
2. **A single generic `work` Bot.** `general` has the `task` "General-purpose coding agent." and model
   `Default`: the planner uses it for everything (feature, bug, test, docs, refactor) and the only quality
   lever is the `model` override. No specialised instructions for reproducing a bug, writing tests,
   documenting for a non-technical reader, refactoring without changing behaviour.
3. **A single `plan` Bot.** The secretary's choice is fake: there's always only `planner`. The
   Coordinator's prompt ("pick … the one whose task fits the work") is ready for more planners, the pool
   isn't.
4. **Three Bots with a skill but no `kinds`** (`intake`, `setup`, `skill-wizard`): intended (interactive
   skills), but for the HUB user they're invisible, because the secretary sees only Bots with `plan` and
   the planner skips them. Workspace setup and skill creation aren't reachable from chat: they must be
   opened as tabs.
5. **No cheap tier** (§1.4): a quick-question Bot costs at least as much as a `Standard` Bot.
6. **Effort ignored on OpenCode**: two Bots differing only in effort are identical on OpenCode.
7. **Git and release have no home.** The delivery instructions (`board/texts.rs`) tell the worker how to
   commit and integrate; a git operation asked by the user (clean up branches, resolve a conflict, prepare
   a tag) has neither a Bot nor safety rules beyond the worker standard. The planner forbids itself
   state-changing git commands, but nothing guides a worker that must use them.
8. **No routing among secretaries.** The user must know who to call: `@luca` for status, `@mario` for
   work, `@giulia` for vague ideas. An average user will almost always write to the same name: the
   Coordinator must handle the common cases alone (status, question, work) without passing the buck.
9. **Risk of misrouting on the Bots' `task`.** The `task` is the only choice signal, both for the
   secretary and the planner: with more Bots of the same `kind`, vague or overlapping texts produce random
   choices.
10. **Presets don't reach those who already have the files**: secretaries are created only on an empty
    list, changed prompts only with "Restore default", changed Bot `task`s only with restoring the Bot.
    Any adoption plan must account for it (§7).

---

## 2. Reference persona and request catalogue

### 2.1 Persona

**Marta**, owner of a small business, has a web management system built by a freelancer and now evolves
it with cli-companion. She knows what she wants to achieve, can't read code, knows git only by name
("save", "go back", "publish"). She writes in Italian, in short sentences, often in the same thread and
almost always to the same secretary. She trusts what she's shown, so the destructive action must be
impossible without an explicit click. She has a budget: she prefers a question to cost little and the
strong model to be used where needed.

Design consequences:

- **one entry point** that handles the common cases (Coordinator), the other secretaries as optional
  specialists;
- **answers without modifications** as first-class citizens (questions, research, status);
- **specialisation in the Bots**, not the secretaries (secretaries don't know the code, by design);
- **safety by construction**: risky operations are Bots disabled by default, with skills that ask for
  confirmation.

### 2.2 Request catalogue

Estimated frequency for the persona (A = several times a day, M = weekly, B = occasional); risk = possible
damage if mishandled (B low, M medium, A high).

| # | Type | Marta's examples | Freq. | Risk | Notes |
|---|---|---|---|---|---|
| R1 | Project status | "where are we?", "what failed yesterday?" | A | B | board read-only |
| R2 | Quick question about the code | "where is the welcome email text changed?", "do we already use Stripe?" | A | B | read-only, short answer |
| R3 | Question about git / history | "what changed this week?", "who touched the orders page?" | M | B | `git log`/`diff` read-only |
| R4 | Research / R&D / exploration | "can we add installment payments? how hard is it?", "compare two PDF libraries" | M | B | long report, no modifications; can end with a proposal |
| R5 | Feature development | "add Excel export of orders" | A | M | the central case |
| R6 | Bug fix | "the cart total is wrong with the discount" | A | M | reproduce before fixing |
| R7 | Refactoring | "the orders code is a tangle, sort it out" | B | A | behaviour must not change |
| R8 | Testing / QA | "add tests for checkout", "verify login works" | M | B | often after R5/R6 |
| R9 | Documentation | "write a guide for my employees", "update the README" | M | B | reader's language, non-technical |
| R10 | Review | "check the work done today" | M | B | already covered by the Reviewer |
| R11 | Git operations | "delete old branches", "resolve the conflict", "go back to yesterday's version" | B | **A** | risk of losing work |
| R12 | Release / deploy | "prepare version 1.4", "publish" | B | **A** | external, often irreversible effects |
| R13 | Queue management | "retry the failed one", "pause", "delete that task" | M | M | Operator, with confirmation for the irreversible |
| R14 | Setup / configuration | "make the workers install dependencies", "change the base branch" | B | M | settings proposals (Project Setup) |
| R15 | Skill creation | "teach the agents our style rules" | B | B | Skill Wizard |
| R16 | Vague idea | "I'd like something to build customer loyalty" | M | B | must be clarified before planning |

---

## 3. Proposed secretary pool

> Historical: the secretaries were removed in 0.32 with the Agents HUB.

Confirmed principle: secretaries are divided by **way of working with the user** (as today), not by
technical domain. Domain diversification goes in the Bots (§4), where there are those who know the code.

### 3.1 `coordinator` — Coordinator (`mario`) — **to be modified**, seeded

- **Role**: the single entry point. It answers on status on its own (R1), opens a **question** or a
  **research** with the right Bot (R2–R4), opens planning for the work (R5–R12), and passes to the
  specialists only what it can't do (R13 → Operator, R14/R15 → interactive Bot tabs, a long R16 →
  Analyst, but with one question it can handle it).
- **Tools**: unchanged (it already has read + `open_plan_task` + `decide_proposal` + `relay_answer` +
  `set_thread_state`). No board-changing tool: the seeded-presets test stays valid.
- **Prompt change** (draft, added to the job; stays under 2000 characters by removing redundancies):

  > Sort each request before acting. A question about the state of the work: answer it from the board yourself. A
  > question about the code, its history or a technical option, with nothing to change: open a planning task with
  > the bot whose task says it answers questions, or researches, if the user wants a deep analysis. A change to the
  > project: open a planning task with the bot whose task says it plans changes. Always pick from the bots you are
  > given (their kinds include plan), by their task. To stop, delete or edit a task, or to change the queue, tell
  > the user to ask a secretary that operates the queue.

- **Justification**: gap 1 and 8 of §1.6. It's the secretary the average user will use for everything;
  routing by the Bot's `task` exploits the existing mechanism (`bot_choice.rs`) without new tools.
- **Overlap**: with the Analyst on vague ideas (it asks at most one question; the Analyst interviews);
  with the Reporter on status (the Reporter is the version that can't open anything, useful for those who
  only want to read).

### 3.2 `analyst` — Analyst (`giulia`) — job unchanged, routing tweak, seeded

- **Role**: R16 (vague ideas) and big jobs that deserve a brief before planning.
- **Tools**: unchanged (`thread_read`, `post_message`, `open_plan_task`).
- **Change**: one sentence for the case "the request is actually a question": open planning with the Bot
  that answers questions instead of interviewing. Without `decide_proposal`, the referral to "Reply"
  remains.
- **Justification**: the value (questions about goal, criteria, exclusions, never technical) is specific
  and not duplicated by the Coordinator.

### 3.3 `reporter` — Reporter (`luca`) — unchanged, seeded

- **Role**: R1, read-only. It's also the "safe" secretary to leave to those who only need to follow along
  (e.g. a partner).
- **Justification**: minimal cost (no task), no risk. Its prompt is already complete
  (`presets/reporter.md`).

### 3.4 `operator` — Operator (`ugo`) — unchanged, opt-in

- **Role**: R13. Retry, reorder, pause, parallelism; stop/delete/close/edit with a confirmation card.
- **Seeded**: **no**, as today. The repository rules (`only_the_presets_that_do_not_change_the_board_are_seeded`
  test) and the persona (trust in what you see) point the same way: it's added from "Add from template".
- **Optional change**: none in the prompt; in the HUB first-launch UI, a suggestion to create it (see §8,
  decision D3).

### 3.5 A new secretary for quick questions? — **evaluated and advised against** as a seeded preset

A `scout` preset ("Explorer", name `sara`, tools `thread_read`, `post_message`, `board_status`,
`task_details`, `open_plan_task`) was evaluated that opens **only** questions and research.

- **Against**: (a) it wouldn't be guaranteed by the code: `open_plan_task` accepts any Bot with `plan`
  (`bot_choice::check`), so the "question Bots only" limit would live in the prompt; (b) it adds a name to
  remember, against gap 8; (c) the secretary's model is the same for all, so it doesn't cost less than the
  Coordinator; (d) a new seeded preset doesn't reach those who already have secretaries (§1.2).
- **For**: a secretary that can never start modification work, to give to a user who only needs to ask.
- **Recommendation**: don't add it now; the modified Coordinator covers R2–R4. If a real limit is needed
  later, the right path is in the code (an `open_question_task` tool accepting only Bots marked as
  "answer", see §7, task T9), not a preset.

### 3.6 How the secretary routes

Routing remains **by the Bot's `task`**, the only signal the engine and the planner already use. For it
to work:

- the `task`s of the Bots of the same `kind` must be **mutually exclusive** and start with the outcome
  verb ("Answers…", "Researches…", "Plans…", "Fixes…");
- the secretary's prompt names the **category** ("the bot whose task says it answers questions"), never
  the id, as the `presets_that_open_or_change_work_say_how_to_choose_the_bot` test requires;
- if the user deleted the right Bot, the secretary chooses the generic planner: acceptable degradation,
  no error.

---

## 4. Proposed Bot pool

All with `agent: None` (the workspace agent), model by **tier** (never by name), plugin skill. "Seeded"
means the migration creates them; "off" that it creates them with `enabled: false` (an existing
`AgentBot` field): visible and ready, but excluded by the secretary (`bot_choice::describe` filters the
enabled ones) and by the planner (the instructions forbid the disabled Bots).

### 4.1 Summary table

| Id | Name | Kinds | Tier | Effort | Skill | Status | Priority |
|---|---|---|---|---|---|---|---|
| `general` | General | `[work]` | Default | — | — | existing, `task` to be refined | must |
| `planner` | Planner | `[plan]` | Strong | high | — | existing, `task` to be refined | must |
| `reviewer` | Reviewer | `[review]` | Strong | high | — | unchanged | — |
| `intake` | Intake | `[]` | Strong | high | `task-intake` | unchanged | — |
| `setup` | Setup | `[]` | Standard | medium | `project-setup` | unchanged | — |
| `skill-wizard` | Skill Wizard | `[]` | Standard | medium | `skill-wizard` | unchanged | — |
| `quick-answer` | Quick Answer | `[plan]` | Standard | low | `code-answer` | **new**, seeded on | must |
| `researcher` | Researcher | `[plan]` | Strong | high | `code-research` | **new**, seeded on | should |
| `bug-fixer` | Bug Fixer | `[work]` | Strong | high | `bug-fix` | **new**, seeded on | must |
| `test-writer` | Test Writer | `[work]` | Standard | medium | `test-qa` | **new**, seeded on | should |
| `docs-writer` | Docs Writer | `[work]` | Standard | medium | `docs-writer` | **new**, seeded on | should |
| `refactorer` | Refactorer | `[work]` | Strong | high | `safe-refactor` | **new**, seeded on | could |
| `git-operator` | Git Operator | `[work]` | Strong | medium | `git-ops` | **new**, seeded **off** | could |
| `release` | Release | `[work]` | Strong | high | `release-prep` | **new**, seeded **off** | could |
| (example) | Security Reviewer | `[review]` | Strong | high | user skill | **non-default**: example in documentation | — |
| (example) | Feature (stack X) | `[work]` | Default | — | user skill with the project conventions | **non-default** | — |

Total defaults: from 6 to 14 (12 on). The readability limit is the secretary's system prompt: only the
Bots with `plan` enter its list (3 lines), so the growth of the `work` Bots doesn't weigh on the
secretary; it weighs on the planner's `get_workspace_settings.bots`, which is a coding agent with a large
context.

### 4.2 Existing Bots to modify

**`general`** — remains the fallback and the feature Bot (R5). A separate "feature" Bot is **advised
against**: it would be identical to General and would make the choice ambiguous.

- proposed `task`: `General-purpose coding agent: new features and any change no specialized bot covers.`
- Model `Default` unchanged: it respects the choice of the workspace's workers
  (`worker_agents[<agent>].model`), which is the lever the user already has.

**`planner`** — the `task` must be made exclusive relative to the two new `plan` Bots.

- proposed `task`: `Plans changes to the project: explores the repository read-only and proposes queue tasks.`

### 4.3 New Bots

**`quick-answer` — Quick Answer** (R2, R3)

- `task`: `Answers a quick question about the code or its git history, read-only, in a few lines. Changes nothing and proposes nothing.`
- Kinds `[plan]`: it's the only `kind` that today (a) a secretary can open, (b) runs in an isolated
  read-only worktree (`board/plan.rs`, `TaskKind::isolated`; [BOARD.MD](BOARD.MD), "Planning tasks"), and
  (c) returns the whole report to the thread. It **requires** the new "Answer" outcome in the planner
  instructions (§7, T1).
- Tier `Standard`, effort `low`: reading a few files and answering doesn't need the strong model; it's the
  most frequent request, so that's where cost matters most. On OpenCode the effort is discarded: the
  "mini" model remains.
- Risk: low (read-only, worktree). Residual risk: a question that actually asks for a modification; the
  skill says to answer and suggest the user ask for the modification, without proposing it.

**`researcher` — Researcher** (R4)

- `task`: `Researches a technical question in depth, read-only: options, feasibility, risks and effort, in a structured report. May propose tasks only if the user asked for them.`
- Kinds `[plan]`, tier `Strong`, effort `high`: the value is in the analysis (comparisons, risks,
  estimates), where the strong model pays off. Outcome: "Answer" with a structured report, or (if the
  request asked for it) a proposal like the Planner.
- Justification for separating it from `quick-answer`: cost (the same question asked to a
  `strong/high` costs several times more) and outcome form (three lines versus a report). Separation
  from the `planner`: the expected outcome is knowledge, not tasks.

**`bug-fixer` — Bug Fixer** (R6)

- `task`: `Fixes a reported bug: reproduces it, adds a failing regression test, fixes the root cause and verifies.`
- Kinds `[work]`, tier `Strong`, effort `high`: the planner instructions already prescribe `strong` for
  "hard bugs"; a dedicated Bot makes the choice explicit instead of a `model` override.
- Risk: medium (changes code), mitigated by the goal review the planner adds for "the fix of a hard bug".

**`test-writer` — Test Writer** (R8)

- `task`: `Adds or improves automated tests for existing behaviour, following the project's test conventions; changes production code only to make it testable.`
- Kinds `[work]`, tier `Standard`, effort `medium`: well-defined, repetitive work. Consistent with the
  worker standard (`board/prompts/engineering_standard.md`, rules *Tests are part of the change* and *E2E
  scenarios*) which the skill mustn't repeat.

**`docs-writer` — Docs Writer** (R9)

- `task`: `Writes or updates documentation (README, guides, comments) for the stated audience and language; does not change behaviour.`
- Kinds `[work]`, tier `Standard`, effort `medium`. The value point is the rule "write for the stated
  reader" (the persona asks for guides for non-technical people), which the generic Bot doesn't have.

**`refactorer` — Refactorer** (R7)

- `task`: `Restructures existing code without changing its behaviour, in small verified steps, with tests run before and after.`
- Kinds `[work]`, tier `Strong`, effort `high`: the persona's risk is high (she can't notice a
  regression), so maximum quality. Priority "could": rare request.

**`git-operator` — Git Operator** (R11) — seeded **off**

- `task`: `Performs git maintenance asked by the user (branch cleanup, conflict resolution, reverting a change) safely: never rewrites shared history or force-pushes.`
- Kinds `[work]`, tier `Strong` (mistakes cost lost work), effort `medium` (the operations are short).
- Why off: it's the only Bot that must use state-changing git commands outside the delivery flow. The
  worker already runs in a worktree with delivery instructions (`board/texts.rs`); operations like "delete
  old branches" touch the shared repository. Verified in the code for the task that produces no commit:
  `complete_task` doesn't require `commit` (`board/report.rs`, `parse_report_fields`), the "no committed
  changes" diffstat (`automation/worktrees.rs`) is informational only, the outcome is Done and worktree and
  branch are cleaned up at close. In local merge, commit, and push deliveries the flow ends cleanly; in
  **pr** mode instead `gh pr create` fails ("No commits between ...") if the worker follows the delivery
  steps literally (`board/texts.rs`, `delivery_steps` and `GIT_DONE`), which don't cover the no-commit case.
  For Git Operator the case is covered by the `git-ops` skill (`agents/presets/git-ops.md`): without a
  commit of its own the worker skips commit, push, PR, and merge and closes `completed` without `commit`.
  It remains open for the other Bots: a line for the no-commit task in the generic delivery steps (a
  separate improvement).
- Read-only git questions (R3) **don't** go here but to `quick-answer`.

**`release` — Release** (R12) — seeded **off**

- `task`: `Prepares a release: version bump, changelog and release notes from the merged work; never publishes, tags remotely or deploys without the user's explicit confirmation.`
- Kinds `[work]`, tier `Strong`, effort `high`. Off because the effects (publication, deploy) are external
  and irreversible and depend on the project; the user enables it when configuring it (possibly with a
  user skill with their project's commands, see §5.3).

### 4.4 Non-default examples

To document (e.g. in [BOARD.MD](BOARD.MD) or in the Bots UI as "ideas"), not to create:

- **Security Reviewer** (`[review]`, Strong/high, user skill with the organisation's checklist): a second
  independent review; making it a default would double the cost of every review.
- **Bot on another agent** (e.g. the Reviewer on OpenCode for an independent review): already provided for
  by `planner_instructions.md` ("a Bot that uses that agent") and by the derived Bots
  (`bots/derived.rs`).
- **Stack Bot** (a user skill with the project's conventions): the user creates it with Skill Wizard.

### 4.5 Compatibility with multiple agents

- No preset names a model (`ModelChoice::Tier`), so the pool applies with Claude Code and OpenCode; the
  `presets_are_well_formed` test already guarantees it.
- On OpenCode the effort is discarded (§1.4): `quick-answer` (Standard/low) and `test-writer`
  (Standard/medium) become equivalent in cost; acceptable, because the outcome difference is in the skill.
- The new skills must be shipped in both integrations' packages (`plugin_skills` of
  `agents/claude_code/plugin_skills.rs` and `agents/opencode/plugin_skills.rs`): it happens on its own for
  every entry of `agents::presets::PRESETS` ([BOARD.MD](BOARD.MD), "Plugin skills and Bots"); verified in
  the code that a new skill requires updating the package on both integrations: the package version depends
  on the text of all the skills (`version_of` in `agents/opencode/plugin.rs`, `plugin_version` in
  `agents/claude_code/plugin.rs`), so readiness becomes `Outdated` until the user updates it (for OpenCode
  the runtime-registered skills are `SKILL_IDS` of the generated `index.ts`). Meanwhile the `AgentGate`
  (`board/agent_gate.rs`) keeps the agent's tasks `queued` with the reason visible; the update is done from
  the plugins dialog, which restarts the app. After the update only the already-open interactive sessions
  need restarting: workers start with the new package already. At acceptance (`board/agent.rs`,
  `resolve_with_bot`) a Bot is refused only if the agent can't load its skill (skill unknown to the build),
  not if the skill isn't installed yet.
- There are two tiers: to have a real cheap tier for `quick-answer`, a third tier (`Light`/`Fast`) is
  needed in the contract (§8, D2).

---

## 5. Proposed skill pool

### 5.1 Common constraints (verified in the `agents/presets.rs` tests)

- kebab-case id = folder name and frontmatter `name`; `description` required;
- **ASCII** text, LF line endings, in English;
- **no agent or model name** (test `skills_name_no_agent_and_no_model`, with a list of forbidden names);
- the worker skills don't repeat the worker standard (`engineering_standard.md`) or the delivery
  instructions: the task's instructions take precedence in case of conflict (`texts/skill.rs`);
- **risk of spontaneous activation**: the plugin skills also appear in the user's interactive sessions
  (they're in the agent's skill list as `cli-companion-notify:<id>`). A generic description ("Use when
  fixing a bug") would make `bug-fix` load in any session. Every worker-skill `description` must therefore
  say it applies **only to a cli-companion task whose Bot names it**, as the existing skills already do
  with "Only works inside a cli-companion terminal".

Common structure of the drafts: `## When this applies`, `## Rules`, `## Workflow`, `## Report` (what to
put in `complete_task.summary`).

### 5.2 New skills

**`code-answer`** — for `quick-answer` (`plan` task)

- Purpose: answer a short question by reading the minimum necessary.
- Draft:

  ```markdown
  ---
  name: code-answer
  description: Answer a short question about this repository or its git history, read-only, for a non-technical user. Only for a cli-companion planning task whose bot names this skill.
  ---
  ## When this applies
  The task asks a question. Nothing has to change in the project.
  ## Rules
  - Read-only: never edit files; git only to read (log, show, diff, blame, status).
  - Do not propose tasks. If the question really asks for a change, answer what you found and
    suggest, in one line, that the user asks for the change.
  - Read the fewest files that answer the question; stop when you can answer.
  ## Report
  Finish with the answer outcome of your instructions: at most 10 lines, plain words, in the language
  of the question; name files only when the user needs them; say what you could not verify.
  ```

**`code-research`** — for `researcher` (`plan` task)

- Purpose: technical investigation with a structured outcome (R4), also feasibility R&D.
- Key rules: read-only; experiments only with build/test whose output git ignores (same rule as
  `planner_instructions.md`); external sources only if the agent has network access and citing them;
  **report** with sections `Question`, `Findings`, `Options` (pros, cons, relative effort),
  `Recommendation`, `Open points`; task proposal only if the request asks for it.

**`bug-fix`** — for `bug-fixer` (`work` task)

- Key rules: reproduce before touching the code (a failing test, or documented steps if not automatable);
  fix the cause, not the symptom; the regression stays as a test; if the bug doesn't reproduce, `ask_user`
  or close `failed` with the tried steps, **never** a blind fix; in the report: cause, fix, test.

**`test-qa`** — for `test-writer` (`work` task)

- Key rules: follow the existing framework and conventions, no new framework without the spec asking for
  it (consistent with the E2E rules of `planner_instructions.md`: "Without a suite, write no scenarios and
  do not propose to set one up"); deterministic tests; a test that reveals a bug isn't "fixed": it's
  reported in `follow_ups`.

**`docs-writer`** — for `docs-writer` (`work` task)

- Key rules: identify reader and language from the spec (default: the request's language); for a
  non-technical reader no jargon and numbered steps; verify every command or path cited in the repository;
  don't change code except in comments.

**`safe-refactor`** — for `refactorer` (`work` task)

- Key rules: green tests before starting (if they're missing on the touched code, write them first); small
  steps, each verified; no change of behaviour, public API, or data format unless requested; in the report
  the list of steps and the proof of equivalence.

**`git-ops`** — for `git-operator` (`work` task)

- Safety rules (blocking):
  - never `push --force`/`--force-with-lease` on shared branches, never rewrite the history of `main` or
    the base branch;
  - never `reset --hard`, `clean -fd`, `branch -D`, `stash drop`, or deleting remote branches **without**
    a confirmation obtained with `ask_user` listing exactly what's lost;
  - before every destructive operation, a save reference (tag or local branch `backup/<date>`) cited in the
    report;
  - git in the task's worktree, not in the user's checkout, unless the spec asks for it; never `stash` on
    the shared stack (the same risk documented for worktrees);
  - in the report: commands run, state before and after, how to go back.

**`release-prep`** — for `release` (`work` task)

- Key rules: version bump and changelog from the integrated commits; build and publish commands **only**
  those documented by the project; publication, remote tags, and deploy only after `ask_user` with the
  summary; without release instructions in the repository, close `failed` asking to configure them
  (possibly with a user skill).

### 5.3 Existing skills to modify

- **`task-intake`** (`agents/presets/task-intake.md`): the section about the Bots cites `general` /
  `reviewer` / `planner` ([BOARD.MD](BOARD.MD), "Plugin skills and Bots"); it should be generalised to
  "choose among the Bots with the right `kind` for the `task`", as `planner_instructions.md` already does,
  so the new Bots are also used by interactive Intake.
- **`skill-wizard`** (`agents/presets/skill-wizard.md`): before creating a skill, compare the request with
  the plugin skills (listed by the app) and suggest using or specialising an existing Bot instead of
  duplicating (e.g. "our rules on bugs" = a user skill to give to a Bot derived from Bug Fixer, not a copy
  of `bug-fix`). **Done (T8)**: `list_skills` returns only the user's skills; the plugin skills (name and
  description) are in the `get_workspace_settings.plugin_skills` field (`automation/settings.rs`), which
  the skill reads together with `bots` (section "Do not duplicate a plugin skill").

### 5.4 How to avoid duplications with user skills

- Separate namespaces: the plugin skills load as `cli-companion-notify:<id>`, the user ones with their own
  name (`worker_skill_invocation`), so they never collide when loading.
- A Bot has **one** skill (`AgentBot.skill: Option<SkillRef>`): to combine project rules and a plugin skill
  the user creates a user skill that includes them; Skill Wizard suggests it (§5.3).
- Presets never depend on user skills (test `presets_are_well_formed`: the skill must be a plugin one).

---

## 6. Routing matrix

Secretary = the one the user probably mentions; the alternative in parentheses (historical column: the
secretaries were removed in 0.32). "Plan→Work" = a `plan` task that proposes `work` tasks, run after
acceptance.

| # | Request | Secretary | Task type | Bot | Skill | Tier / effort |
|---|---|---|---|---|---|---|
| R1 | Project status | Reporter (Coordinator) | none | — | — | the secretary's model |
| R2 | Quick question about the code | Coordinator (Analyst) | `plan`, Answer outcome | `quick-answer` | `code-answer` | Standard / low |
| R3 | Question about git / history | Coordinator | `plan`, Answer outcome | `quick-answer` | `code-answer` | Standard / low |
| R4 | Research / R&D / exploration | Coordinator (Analyst) | `plan`, Answer outcome (or proposal if asked) | `researcher` | `code-research` | Strong / high |
| R5 | Feature development | Coordinator (Analyst if vague) | Plan→Work (+ review if ≥2 tasks) | `planner` → `general` (+ `reviewer`) | — | Strong/high → Default (+ Strong/high) |
| R6 | Bug fix | Coordinator | Plan→Work + review | `planner` → `bug-fixer` + `reviewer` | `bug-fix` | Strong/high → Strong/high |
| R7 | Refactoring | Coordinator | Plan→Work + review | `planner` → `refactorer` + `reviewer` | `safe-refactor` | Strong/high → Strong/high |
| R8 | Testing / QA | Coordinator | Plan→Work | `planner` → `test-writer` | `test-qa` | Strong/high → Standard/medium |
| R9 | Documentation | Coordinator | Plan→Work | `planner` → `docs-writer` | `docs-writer` | Strong/high → Standard/medium |
| R10 | Review | Coordinator | Plan→Review (or automatic goal review) | `planner` → `reviewer` | — | Strong/high |
| R11 | Git operations | Coordinator | Plan→Work | `planner` → `git-operator` (if on; otherwise the planner asks to enable it) | `git-ops` | Strong/high → Strong/medium |
| R12 | Release / deploy | Coordinator | Plan→Work | `planner` → `release` (if on) | `release-prep` | Strong/high → Strong/high |
| R13 | Queue management | Operator (opt-in) | none (action or confirmation card) | — | — | the secretary's model |
| R14 | Setup / configuration | none: the secretary points to the tab | interactive session | `setup` | `project-setup` | Standard / medium |
| R15 | Skill creation | none: the secretary points to the tab | interactive session | `skill-wizard` | `skill-wizard` | Standard / medium |
| R16 | Vague idea | Analyst (Coordinator with one question) | interview → Plan→Work | `planner` → as R5 | — | as R5 |

Notes:

- R11 and R12 with the Bot off: the planner, per its instructions ("If the Bot you would need is disabled
  or not ready, do not propose: complete with the question for the user"), closes with a question naming
  the Bot. It's the intended behaviour: the user consciously enables the risky Bot.
- R14 and R15 remain outside the HUB by choice (the skills are interactive and propose settings to
  approve). The Coordinator must be able to say so: today no secretary prompt mentions it (§7, T6).

---

## 7. Adoption plan

### 7.1 What happens to those who already have the files

| Element | New user | Existing user |
|---|---|---|
| New Bots | created by migration step v4 (the new file goes through all steps) | created **once** by step v4 if the id is missing; free names like "Researcher 2" if taken |
| Changed `task` of `general` / `planner` | from the preset | updated **once** by step v5 only if the `task` is still the preset's old text; a custom text stays (§8, D4) |
| Secretaries (changed prompts) | from seeding | **unchanged** until the user uses "Restore default" |
| New plugin skills | in the agent's package | at the next package update (readiness `outdated`) |
| Queued tasks | — | unchanged (Bot snapshot) |

### 7.2 Implementation tasks (ordered)

Every task is designed to become a spec for a worker. Size: S (< half a day of worker), M, L.

**T1 — "Answer" outcome of planning tasks** · must · M · no dependency

- `src-tauri/src/board/prompts/planner_instructions.md`: a third `complete_task` outcome: if the request
  is a question (or the Bot's skill asks for it), no proposal, a `summary` starting with "Answer:".
- `src-tauri/src/hub/events/texts.rs` (`plan_without_proposal`): a different title for a report starting
  with "Answer:" (e.g. "Answer: <title>") instead of "Planning ended without a proposal".
- `src/lib/plan.ts`: `planQuestions` mustn't treat answers as questions; an optional `planAnswer` and an
  "Answer" badge in the detail.
- Tests: `hub/events/texts.rs`, `src-tauri/src/automation/tests/plan.rs`, frontend tests of `plan.ts`.
- Risk: the planner instructions are shared by all `plan` Bots; the Answer outcome mustn't become a
  shortcut for the Planner not to propose (rule: only if the request asks for no modifications).

**T2 — New plugin skills** · must (`code-answer`, `bug-fix`), should/could (the others) · M · no
dependency

- One file per skill in `src-tauri/src/agents/presets/<id>.md` (drafts in §5.2) and an entry in
  `agents::presets::PRESETS`.
- The `agents/presets.rs` tests (ASCII, forbidden names, frontmatter) already cover the constraints; update
  the tests that count the skills (e.g. `bots/skills.rs` uses `PLUGIN_SKILLS.len()`: it adapts on its own).
- Verify the package of both integrations (the `skills/<id>/` folders of the Claude Code plugin and the
  OpenCode commands) and the `outdated` readiness after the update.

**T3 — New Bots: presets and v4 migration** · must · M · depends on T2 (the skills must exist:
`presets_are_well_formed` test)

- `src-tauri/src/bots/presets.rs`: new entries in `PRESETS` (fixed-size array: from 6 to the new number),
  with the fields of §4.3; update `the_presets_come_in_order`,
  `each_preset_has_the_model_effort_and_skill_of_its_job`,
  `each_preset_runs_only_the_task_kinds_of_its_job`.
- `BotPreset` has no `enabled` field: for the off Bots an `enabled_by_default: bool` field (or equivalent)
  is needed, used by `BotPreset::bot()`, or we accept all of them on (§8, D5).
- `src-tauri/src/bots/migrations.rs`: a frozen `add_domain_bots` step (3→4) that adds the Bots with JSON
  written out explicitly (not from `PRESETS`, per the frozen-steps rule), skips the present ids, and uses
  `free_name`. **Warning**: `migrations.rs`'s `free_name` compares only the Bots' names, while
  `agent_bots::ensure_free` also forbids the secretaries' names; a secretary named `researcher` would make
  the "Researcher" Bot unsavable from the editor (`ensure_free` compares in lowercase). Names with a space
  ("Quick Answer", "Bug Fixer") can never be a secretary handle; single-word ones ("Researcher", "Release",
  "Refactorer") can: the step must also receive the secretaries' names (today it doesn't read them) or the
  presets must use names with a space.
- `src-tauri/src/bots.rs`: add the step to the list; `bots/tests.rs`: `schema_version` 4, v3 → v4 fixture,
  test "a deleted Bot doesn't come back", test `the_steps_match_the_presets_of_the_current_release`.
- ts-rs bindings: no type changes unless a field is added to `AgentBot`; with `enabled_by_default` only the
  preset changes (internal Rust), not `AgentBot.ts`.

**T4 — More exclusive `task` for `general` and `planner`** · must · S · depends on T3 (same file and same
tests)

- Texts of §4.2 in `bots/presets.rs` and decision D4 for existing users (no step, or a step that updates
  the `task` only if it's still identical to the preset's old text: safe, because a text equal to the old
  preset isn't a customisation).

**T5 — Coordinator and Analyst prompts** · must · S · depends on T1 and T3 (the routing names Bot
categories that must exist)

- `src-tauri/src/hub/settings/presets/coordinator.md` and `analyst.md` (draft in §3.1); `presets.rs` tests
  (length, ASCII, "the bots you are given", "kinds", no `` `general` ``).
- A warning in the secretaries UI when a preset-born secretary's prompt differs from the current preset
  (proposal: "An updated version is available: Restore default"), so existing users receive the routing.
  Requires comparing `Secretary.system_prompt` with `SecretaryPreset::prompt_text()`: a field computed in
  the view or a comparison in the frontend with `HubSecretaryPreset.system_prompt` (already exposed by
  `presets::views`). No new binding in the second case.

**T6 — The secretary points to the tabs for setup and skills** · should · S · depends on T5

- One sentence in the Coordinator prompt: to configure the workspace or create a skill, open the Setup or
  Skill Wizard Bot from the terminal panel. No new tool.

**T7 — `task-intake` generic over the Bots** · should · S · depends on T3

- `src-tauri/src/agents/presets/task-intake.md`: Bot choice by `kind` and `task`, like
  `planner_instructions.md`; update the section of [BOARD.MD](BOARD.MD).

**T8 — Skill Wizard and plugin skills** · could · M · depends on T2

- Expose the plugin skills to the Wizard (a field in `get_workspace_settings` or a list in the skill text)
  and the anti-duplication rule of §5.3.

**T9 — `open_question_task` tool with the limit in code** · could · L · depends on T1, T3

- Only if a secretary that can never start modifications is wanted (§3.5): a flag on the Bot (e.g.
  `answers_only`) or a dedicated `kind`, with `bot_choice::check` verifying it. It affects `AgentBot`
  (binding `AgentBot.ts`), migration, Bots UI. Not to be done before measuring the use of T1–T5.

**T10 — Cheap tier** · could · L · independent

- `ModelTier::Light` (or `Fast`) in the `agents/contracts/models.rs` contract, suggested entries per
  integration, `tier_models` with three tiers, ts-rs bindings of `ModelTier`, Bot editor UI,
  `planner_instructions.md` (text about tiers). Then `quick-answer` moves to `Light`.

**T11 — Documentation** · must · S · after T1–T5

- [BOARD.MD](BOARD.MD) ("Plugin skills and Bots", "A task's agent and model") updated;
  non-default examples of §4.4.

Recommended order: T2 → T1 → T3 → T4 → T5 → T11 (the "must" core), then T6, T7, T8, and only after a
period of use T9 and T10. Every step leaves the app coherent: skills without Bots are harmless, the Answer
outcome without `quick-answer` is never chosen by the Planner, the Bots without updated prompts are still
chosen by the planner.

### 7.3 Open risks

- **Quality of the Bot choice by a local model**: the secretary can run on a small model (local
  OpenAI-compatible provider); with three `plan` Bots the choice must stay trivial (exclusive `task`s,
  initial verb). To be tried with the model recommended in the documentation.
- **Spontaneous activation of worker skills** in interactive sessions (§5.1): descriptions to be reviewed
  carefully and tried in a normal session.
- **Answer outcome abused** by the Planner to avoid proposing (T1): strict rule and tests on the
  instructions.
- **`work` task without commits in pr mode**: closed for `git-operator` (the `git-ops` skill makes it skip
  commit, push, PR, and merge and close `completed` without `commit`); open for the generic delivery texts
  in pr mode (`board/texts.rs`), where `gh pr create` fails if another Bot closes without commits following
  the steps literally (§4.3). Local merge, commit, and push end cleanly.
- **Cost**: 12 Bots on cost nothing until they're chosen, but `bug-fixer` and `refactorer` are `strong/high`
  where before the planner could choose `general` with the workspace model: the average cost of a bug
  rises. It's intended (quality), but it must be said in the documentation.

---

## 8. Open decisions

| # | Decision | Options | Recommendation |
|---|---|---|---|
| D1 | How to answer questions about the code | (a) "Answer" outcome of `plan` tasks + `quick-answer`/`researcher` Bots; (b) new `TaskKind` `ask`; (c) new secretary tool that launches an agent without a task | **(a)**: reuses the read-only worktree, the whole report in the thread, the existing Bot choice; (b) touches `TaskKind`, roles, Bot migrations, and UI for a gain only in clarity; (c) breaks the "everything goes through the board" principle |
| D2 | Cheap tier for questions | (a) stay on `Standard` + `low` effort; (b) add `Light` (T10) | **(a) now, (b) after** measuring how many questions arrive: (b) changes a contract shared by all integrations |
| D3 | Operator seeded? | (a) opt-in as today; (b) seeded | **(a)**, with a suggestion in the first-launch UI ("Do you want a secretary that manages the queue?"): the seeded-presets test expresses a safety rule that still applies |
| D4 | `task` updated for those who already have `general` and `planner` | (a) no migration (restore only); (b) a step that updates the text only if identical to the old preset | **(b)**: no customisation lost and correct routing for everyone; without it, existing users would have two `plan` Bots with overlapping texts |
| D5 | Risky Bots (`git-operator`, `release`) | (a) seeded off; (b) non-default, examples only; (c) seeded on | **(a)**: visible and ready, but the user enables them on purpose; the planner explains why they're needed. Requires `enabled_by_default` in the preset (T3). To avoid the field: **(b)** |
| D6 | A "feature" Bot separate from General | (a) no, General is the feature Bot; (b) yes | **(a)**: two identical Bots make the choice random |
| D7 | A dedicated secretary for quick questions | (a) no, extended Coordinator; (b) opt-in `scout` preset; (c) seeded preset | **(a)** (reasons in §3.5); re-evaluate with T9 if a real limit is needed |
| D8 | Updating existing secretaries | (a) only "Restore default"; (b) "updated version" warning in the UI (T5); (c) automatic prompt migration | **(b)**: (c) would overwrite prompts the user may have customised, and today nothing distinguishes an untouched prompt from a modified one except the textual comparison |
| D9 | How many new skills in the first release | (a) all 7; (b) only `code-answer` and `bug-fix`, the others later | **(b)** as a first stage, because they cover the two most frequent requests (R2, R6) and the spontaneous-activation risk (§5.1) is verified on two skills before seven |
