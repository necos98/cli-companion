//! Definizione dei tool MCP e delle istruzioni del server (le legge il
//! modello: inglese, concise). Cinque insiemi: i tool del worker di un task, quelli
//! del revisore (il worker di un task `review`), del pianificatore (task `plan`,
//! in `planner`), dell'assistente (in `assistant`) e quelli di una sessione normale (Intake compreso). Quali metodi
//! spettano a ogni ruolo lo decide la tabella di
//! `crate::automation::roles`: un test verifica che i tool coincidano.

use crate::agents::{registry, tier_models, PermissionMode, TierModels};
use crate::automation::settings::REASON_MAX;
use crate::automation::{Gates, Method, Role};
use crate::board::{TaskStatus, MAX_TASKS_PER_BOARD, OPTIONS_MAX, OPTION_MAX, QUESTION_MAX};
use crate::workspaces::{
    DeliveryMode, MergeMethod, MAX_COMMAND_LEN, MAX_E2E_TIMEOUT_MIN, MAX_LAUNCH_NAME_LEN, MAX_PATCH_AGENTS,
    MAX_PATCH_LAUNCHES, MAX_PATCH_REPOS, MAX_REPO_COMMANDS, MAX_REPO_COMMAND_LEN, MAX_REPO_PATH_LEN, MAX_RULES_LEN,
    MIN_E2E_TIMEOUT_MIN,
};
use serde_json::{json, Value};

mod assistant;
mod planner;
mod project;

pub use assistant::assistant_tool_specs;
use assistant::{assistant_tools, ASSISTANT_INSTRUCTIONS};
pub use planner::planner_tools;
use planner::PLANNER_INSTRUCTIONS;
use project::{add_goal_fields, project_tools, PROJECT_INSTRUCTIONS};

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
    })
}

/// Descrizione del campo `model` di un task. I nomi vengono dall'agente del task
/// (qui quelli del predefinito, come esempio).
pub(super) fn model_description(models: Option<TierModels>) -> String {
    match models {
        Some(TierModels { standard, strong }) => format!(
            "Model of the task's agent (e.g. {standard} for well-defined work, {strong} for design or risk). \
             Omit for the workspace default."
        ),
        None => "Model of the task's agent, as that agent names it. Omit for the workspace default.".to_string(),
    }
}

/// Descrizione del campo `model` di `propose_tasks`: li' e' un override facoltativo
/// del modello del Bot.
pub(super) fn proposed_model_description(models: Option<TierModels>) -> String {
    match models {
        Some(TierModels { standard, strong }) => format!(
            "Optional Bot model override (ids: get_workspace_settings.agents[].models): {standard} \
             for well-defined work, {strong} for design, risky."
        ),
        None => {
            "Optional Bot model override, as its agent names it (get_workspace_settings.agents[].models).".to_string()
        }
    }
}

/// Descrizione del campo `bot` di un task (obbligatorio in `propose_tasks`).
const BOT_DESCRIPTION: &str = "Bot id (get_workspace_settings.bots) with the task kind in `kinds`, by `task`; \
    `general` only for work.";

/// Campi di un task proposto (`propose_tasks`) o modificato (`update_task`).
fn task_properties(with_id: bool) -> Value {
    let mut props = json!({
        "title": {
            "type": "string",
            "minLength": 1,
            "maxLength": 80,
            "description": "Short title."
        },
        "task": {
            "type": "string",
            "minLength": 1,
            "maxLength": 100000,
            "description": "Complete specification for a worker that cannot see this conversation: Goal, Context, Constraints, Done when, Verify (commands)."
        },
        "depends_on": {
            "type": "array",
            "items": { "type": "string" },
            "maxItems": 50,
            "description": "Ids that must be done first (same proposal or queue). No cycles."
        },
        "repo": {
            "type": ["string", "null"],
            "maxLength": 256,
            "description": "Multi-repo workspaces: repository folder relative to the root; omit or '.' for the root."
        },
        "agent": {
            "type": ["string", "null"],
            "description": "Agent id (get_workspace_settings.agents); omit for the workspace agent."
        },
        "bot": {
            "type": ["string", "null"],
            "description": "Bot id from get_workspace_settings.bots; null = none."
        },
        "model": {
            "type": ["string", "null"],
            "pattern": crate::validate::MODEL_SHAPE_PATTERN,
            "description": model_description(tier_models(registry::default_agent()))
        },
        "kind": {
            "type": "string",
            "enum": ["work", "review"],
            "description": "review = a reviewer checks the integrated result of its depends_on (at least one). Default work."
        },
        "e2e": {
            "type": "boolean",
            "description": "Must pass the repo E2E tests; needs the repo E2E config. Default false."
        }
    });
    if with_id {
        props["id"] = json!({
            "type": "string",
            "pattern": "^[a-z0-9][a-z0-9-]{0,39}$",
            "description": "Unique id: lowercase letters, digits, '-', 1..40 chars. Names the branch task/<id>."
        });
    }
    props
}

/// `propose_tasks` per sessioni e pianificatore: una proposta che l'utente decide.
fn propose_tasks_tool() -> Value {
    propose_tasks_schema(
        "Propose tasks for this workspace's queue. The user accepts or discards it in the app; nothing starts \
         before and you get no answer: never wait. All-or-nothing validation: unique ids (also vs queue and \
         proposals), valid dependencies, no cycles, existing repo. Returns {proposal, status: \"pending\"}.",
        false,
    )
}

/// `propose_tasks` del revisore: niente decisione dell'utente, le correzioni
/// entrano subito in testa alla coda e `blocks` fa aspettare altri task.
fn reviewer_propose_tasks_tool() -> Value {
    propose_tasks_schema(
        "Queue the fix tasks and the new review. No approval: after all-or-nothing validation they are accepted at \
         once, at the HEAD of the queue; queued or standby tasks depending on the reviewed work wait for the new review. \
         Returns {status: \"accepted\", tasks, waiting}.",
        true,
    )
}

/// Campo `tasks` di `propose_tasks`: i task proposti, in ordine di coda.
fn proposed_tasks_property() -> Value {
    let mut proposed = task_properties(true);
    proposed["model"] = json!({
        "type": ["string", "null"],
        "pattern": crate::validate::MODEL_SHAPE_PATTERN,
        "description": proposed_model_description(tier_models(registry::default_agent()))
    });
    proposed["bot"] = json!({ "type": "string", "description": BOT_DESCRIPTION });
    proposed["agent"] = json!({ "type": "string", "description": "Must equal the Bot's agent: omit." });
    json!({
        "type": "array",
        "minItems": 1,
        "maxItems": 20,
        "items": {
            "type": "object",
            "properties": proposed,
            "required": ["id", "title", "task", "bot"],
            "additionalProperties": false
        },
        "description": "In queue order."
    })
}

fn propose_tasks_schema(description: &str, with_blocks: bool) -> Value {
    let mut props = json!({ "tasks": proposed_tasks_property() });
    if with_blocks {
        props["blocks"] = json!({
            "type": "array",
            "items": { "type": "string" },
            "maxItems": MAX_TASKS_PER_BOARD,
            "description": "Other queued or standby tasks to hold until the new review is done (same code, or they assume \
                            the reviewed result works)."
        });
    }
    tool("propose_tasks", description, props, &["tasks"])
}

fn get_task_details_tool() -> Value {
    tool(
        "get_task_details",
        "Full detail of one task: specification, dependencies, status, report, note, worktree.",
        json!({ "id": { "type": "string", "description": "Id of the task." } }),
        &["id"],
    )
}

/// `get_workspace_settings` for the automated readers (planner, reviewer): read-only,
/// so it does not mention `propose_settings`.
fn read_settings_tool() -> Value {
    tool(
        "get_workspace_settings",
        "Read the Bots, the enabled agents (models, readiness) and the repositories (e2e: null = none).",
        json!({}),
        &[],
    )
}

fn list_tasks_tool() -> Value {
    queue_tool(
        "List the task queue: counts per status, pending proposals and one \
         compact row per task (id, title, status, kind unless work, verdict for reviews, attention, waiting_on, summary, note, fail_reason, blocked_by). \
         fail_reason: worker_failed|worker_exited|stopped|interrupted|start_failed. \
         blocked_by: failed dependencies.",
    )
}

/// `list_tasks` del revisore: gli serve solo l'ordine e le attese, per scegliere `blocks`.
fn reviewer_list_tasks_tool() -> Value {
    queue_tool("List the queue: one row per task (id, title, status, kind, waiting_on, origin), in queue order.")
}

fn queue_tool(description: &str) -> Value {
    tool(
        "list_tasks",
        description,
        json!({
            "status": {
                "type": "array",
                "items": { "type": "string", "enum": TaskStatus::ALL.map(TaskStatus::as_str) },
                "description": "Only tasks in these statuses (default: all)."
            }
        }),
        &[],
    )
}

/// Tool che prende solo l'id di una proposta pendente.
fn proposal_tool(name: &str, description: &str) -> Value {
    tool(name, description, json!({ "id": { "type": "string", "description": "Proposal id." } }), &["id"])
}

/// `update_proposal`: i task sono quelli di `propose_tasks`; lo schema non li ripete (pesa
/// quanto `propose_tasks`) e li valida il server con lo stesso parser.
fn update_proposal_tool() -> Value {
    tool(
        "update_proposal",
        "Replace the tasks of a pending proposal (same fields and validation as propose_tasks). All-or-nothing; accepting stays the user's.",
        json!({
            "id": { "type": "string", "description": "Proposal id." },
            "tasks": {
                "type": "array",
                "minItems": 1,
                "maxItems": 20,
                "items": { "type": "object" },
                "description": "The new tasks, objects exactly as in propose_tasks."
            }
        }),
        &["id", "tasks"],
    )
}

pub fn session_tools() -> Vec<Value> {
    let mut update = task_properties(false);
    update["id"] = json!({ "type": "string", "description": "Id of the task to change." });
    vec![
        propose_tasks_tool(),
        list_tasks_tool(),
        get_task_details_tool(),
        tool(
            "update_task",
            "Change a queued, standby or failed task: omitted fields stay, null clears repo, agent, model and bot (a new bot re-applies its settings). repo is fixed once \
             the task has a worktree. Returns the task without its text.",
            update,
            &["id"],
        ),
        tool(
            "delete_task",
            "Delete a queued, standby or failed task that no unfinished task depends on.",
            json!({ "id": { "type": "string", "description": "Id of the task." } }),
            &["id"],
        ),
        proposal_tool("get_proposal", "A pending proposal with its full task specs (ids are in list_tasks)."),
        update_proposal_tool(),
        proposal_tool("discard_proposal", "Discard a pending proposal (e.g. a duplicate or wrong one)."),
        tool(
            "save_skill",
            "Create or update a global user skill, usable in every project as /<name>. The app generates \
             SKILL.md and its frontmatter from your fields. Fails on a hand-written skill with that name. Returns {name, \
             invocation, store_path, synced: [{env, ok, error?}]}.",
            skill_properties(),
            &["name", "description", "body"],
        ),
        tool("list_skills", "List the skills saved with save_skill: [{name, description}].", json!({}), &[]),
        tool(
            "delete_skill",
            "Delete a skill saved with save_skill everywhere; hand-written ones are never touched.",
            json!({ "name": { "type": "string" } }),
            &["name"],
        ),
        tool(
            "get_workspace_settings",
            "Read the workspace settings that propose_settings can change, the enabled agents (models, permission rule \
             syntax, readiness), the Bots (task, agent, model, effort, skill), the repositories with their configuration (null = none), the allowed values, the limits and the \
             pending settings proposals.",
            json!({}),
            &[],
        ),
        tool(
            "propose_settings",
            "Propose changes to the workspace settings. Only the fields you pass change. The user approves or discards the \
             proposal in the app; fields that run commands or widen permissions are shown to the user as sensitive. Nothing \
             changes before the decision and you get NO feedback after it: never wait. All-or-nothing validation. Returns \
             {proposal, status: \"pending\"}.",
            settings_properties(),
            &["reason"],
        ),
    ]
}

/// Campi di `propose_settings`; i limiti rispecchiano la validazione di
/// `crate::workspaces`. Modelli e regole di permesso dipendono dall'agente:
/// li descrive `get_workspace_settings` in `agents`.
pub(super) fn settings_properties() -> Value {
    let commands = json!({
        "type": "array",
        "items": { "type": "string", "maxLength": MAX_REPO_COMMAND_LEN },
        "maxItems": MAX_REPO_COMMANDS,
        "description": "Single-line commands in order; replaces the list."
    });
    json!({
        "reason": { "type": "string", "minLength": 1, "maxLength": REASON_MAX, "description": "Why, shown to the user." },
        "worker_rules": {
            "type": "string",
            "maxLength": MAX_RULES_LEN,
            "description": "Full text for the workers; empty clears."
        },
        "agent": {
            "type": ["string", "null"],
            "description": "Worker agent of the workspace (id from get_workspace_settings.agents); null = the global default."
        },
        "worker_agents": {
            "type": "object",
            "maxProperties": MAX_PATCH_AGENTS,
            "additionalProperties": {
                "type": "object",
                "properties": {
                    "model": { "type": ["string", "null"], "description": "Null = agent default." },
                    "allow": { "type": "array", "items": { "type": "string" } },
                    "deny": { "type": "array", "items": { "type": "string" } }
                },
                "additionalProperties": false
            },
            "description": "Key = agent id. allow/deny replace the list. Models and rule syntax: get_workspace_settings.agents."
        },
        "worker_permission": { "type": "string", "enum": PermissionMode::ALL.map(PermissionMode::as_str) },
        "delivery": {
            "type": "object",
            "properties": {
                "mode": { "type": "string", "enum": DeliveryMode::ALL.map(DeliveryMode::as_str) },
                "parallel": { "type": "boolean" },
                "merge_method": { "type": "string", "enum": MergeMethod::ALL.map(MergeMethod::as_str) }
            },
            "additionalProperties": false,
            "description": "Omitted fields stay."
        },
        "use_schedule": { "type": "boolean" },
        "default_launch": {
            "type": ["string", "null"],
            "description": "\"shell\", a launch id, a builtin id or bot:<id> (see allowed.default_launch); null = inherit."
        },
        "launches": {
            "type": "array",
            "maxItems": MAX_PATCH_LAUNCHES,
            "items": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "name": { "type": "string", "maxLength": MAX_LAUNCH_NAME_LEN },
                    "command": { "type": "string", "maxLength": MAX_COMMAND_LEN }
                },
                "required": ["name", "command"],
                "additionalProperties": false
            },
            "description": "Full list replacing the current one; keep the id of existing launches."
        },
        "repos": {
            "type": "object",
            "maxProperties": MAX_PATCH_REPOS,
            "additionalProperties": {
                "type": ["object", "null"],
                "properties": {
                    "base_branch": { "type": ["string", "null"] },
                    "container_root": { "type": ["string", "null"] },
                    "copy_ignored": { "type": "array", "items": { "type": "string" }, "maxItems": MAX_REPO_COMMANDS },
                    "setup": commands,
                    "cleanup": commands,
                    "remove_force": { "type": "boolean" },
                    "e2e": {
                        "type": ["object", "null"],
                        "properties": {
                            "command": { "type": "string", "maxLength": MAX_REPO_COMMAND_LEN },
                            "junit": { "type": "string", "maxLength": MAX_REPO_PATH_LEN },
                            "timeout_min": { "type": "integer", "minimum": MIN_E2E_TIMEOUT_MIN, "maximum": MAX_E2E_TIMEOUT_MIN }
                        },
                        "required": ["command", "junit"],
                        "additionalProperties": false
                    }
                },
                "additionalProperties": false
            },
            "description": "Key = repository folder ('.' = root); null removes its config."
        }
    })
}

/// Campi di `save_skill`; i limiti rispecchiano `user_skills::validate`.
fn skill_properties() -> Value {
    json!({
        "name": { "type": "string", "pattern": "^[a-z0-9][a-z0-9-]{0,39}$", "description": "Slug, 1..40 chars." },
        "description": {
            "type": "string",
            "minLength": 1,
            "maxLength": 1024,
            "description": "One line: what the skill does and when to use it."
        },
        "body": { "type": "string", "minLength": 1, "maxLength": 102400, "description": "Markdown instructions, no frontmatter." },
        "files": {
            "type": "array",
            "maxItems": 20,
            "items": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative, '/' separated." },
                    "content": { "type": "string", "maxLength": 204800 }
                },
                "required": ["path", "content"],
                "additionalProperties": false
            },
            "description": "Extra text files."
        }
    })
}

/// Campo `tests` di `complete_task` (worker e revisore).
fn tests_property() -> Value {
    json!({
        "type": "array",
        "maxItems": 50,
        "items": {
            "type": "object",
            "properties": {
                "command": { "type": "string", "maxLength": 1000, "description": "The test command." },
                "result": { "type": "string", "enum": ["passed", "failed", "not_run"] },
                "details": { "type": "string", "maxLength": 2000, "description": "Failures, or why not run." }
            },
            "required": ["command", "result"],
            "additionalProperties": false
        },
        "description": "Test commands run and their results."
    })
}

/// Attesa massima (secondi) di `get_e2e_result`: il server dell'app valida lo stesso limite.
pub(crate) const E2E_MAX_WAIT_SECONDS: u64 = 25;

/// `run_e2e` e `get_e2e_result`: eseguiti dall'app, per worker e revisore.
fn e2e_tools() -> [Value; 2] {
    [
        tool(
            "run_e2e",
            "Run the repository's configured E2E command through the app, in your working folder, and read its JUnit \
             report. Returns at once {run_id, status: \"running\"}; then call get_e2e_result. One run at a time per \
             folder. Fails without E2E configuration. Only the app's run counts for the E2E gate of complete_task.",
            json!({}),
            &[],
        ),
        tool(
            "get_e2e_result",
            "Result of the last E2E run of your task: status running, passed, failed or error; totals, failed tests \
             (file, message), duration, commit, JUnit path and, on error, the output tail. While running, call it again \
             with wait_seconds.",
            json!({
                "run_id": {
                    "type": "string",
                    "maxLength": 64,
                    "description": "Run to read; default the last run of your task."
                },
                "wait_seconds": {
                    "type": "integer",
                    "minimum": 0,
                    "maximum": E2E_MAX_WAIT_SECONDS,
                    "description": "Wait up to this many seconds for a running run to finish (default 0)."
                }
            }),
            &[],
        ),
    ]
}

pub fn worker_tools() -> Vec<Value> {
    let mut tools = vec![
        tool(
            "get_task",
            "FIRST call of every automated session: returns your task, the working instructions, the environment, the delivery \
             steps and, after a retry, `previous_attempt`. Also `dependencies` (reports of the tasks you \
             depend on), when present.",
            json!({}),
            &[],
        ),
        tool(
            "complete_task",
            "ALWAYS call it at the end: completed once the work is delivered as the delivery steps say, failed if you cannot \
             complete or deliver (blocked is accepted as failed). The tab closes by itself afterwards.",
            json!({
                "status": {
                    "type": "string",
                    "enum": ["completed", "failed"],
                    "description": "completed = delivered; failed = could not complete or deliver (say why in summary)."
                },
                "summary": {
                    "type": "string",
                    "minLength": 1,
                    "maxLength": 50000,
                    "description": "What you did, files touched, test results, open issues."
                },
                "commit": { "type": "string", "maxLength": 100, "description": "Hash of your last commit, if any." },
                "pr_url": { "type": "string", "maxLength": 500, "description": "Link of the pull request (PR mode)." },
                "files_changed": {
                    "type": "array",
                    "items": { "type": "string", "maxLength": 512 },
                    "maxItems": 500,
                    "description": "Changed files, relative to your working folder."
                },
                "tests": tests_property(),
                "follow_ups": {
                    "type": "array",
                    "items": { "type": "string", "maxLength": 2000 },
                    "maxItems": 100,
                    "description": "Things left to do or check outside your task."
                }
            }),
            &["status", "summary"],
        ),
    ];
    tools.extend(e2e_tools());
    tools
}

/// Tool del revisore: i due del worker (con `get_task` e `complete_task` propri)
/// piu' quelli di sessione che gli servono (anche la lettura delle impostazioni,
/// per scegliere Bot e modello dei task di correzione), piu' i due E2E.
pub fn reviewer_tools() -> Vec<Value> {
    let mut tools = vec![
        tool(
            "get_task",
            "FIRST call of every automated session: returns your review task, the reviewer instructions, the environment and \
             `reviewed_tasks` (the reports of the tasks under review).",
            json!({}),
            &[],
        ),
        tool(
            "complete_task",
            "ALWAYS call it last: completed with a verdict once the review is done (after propose_tasks for the fixes, if \
             any), failed if it could not be done. The tab then closes.",
            json!({
                "status": {
                    "type": "string",
                    "enum": ["completed", "failed"],
                    "description": "completed = review done; failed = could not review (say why in summary)."
                },
                "summary": {
                    "type": "string",
                    "minLength": 1,
                    "maxLength": 50000,
                    "description": "What you checked and what you found."
                },
                "verdict": {
                    "type": "string",
                    "enum": ["passed", "issues"],
                    "description": "Required with completed."
                },
                "findings": {
                    "type": "array",
                    "items": { "type": "string", "maxLength": 2000 },
                    "maxItems": 100,
                    "description": "The problems found: required (non-empty) with issues; suggestions are allowed with passed."
                },
                "tests": tests_property()
            }),
            &["status", "summary"],
        ),
        get_task_details_tool(),
        reviewer_propose_tasks_tool(),
        reviewer_list_tasks_tool(),
        read_settings_tool(),
    ];
    tools.extend(e2e_tools());
    tools
}

/// `ask_user`: condiviso da worker e pianificatore, sempre disponibile.
fn ask_user_tool() -> Value {
    tool(
        "ask_user",
        "Ask the user one blocking question through the app, only when the code cannot settle the doubt. One at a \
         time: a second question is refused until the first is answered. Returns at once; then end your turn: the \
         answer arrives as the user's next message in this terminal.",
        json!({
            "question": {
                "type": "string",
                "minLength": 1,
                "maxLength": QUESTION_MAX,
                "description": "One clear question, with the context needed to answer it."
            },
            "options": {
                "type": "array",
                "maxItems": OPTIONS_MAX,
                "items": { "type": "string", "minLength": 1, "maxLength": OPTION_MAX },
                "description": "Short choices the user can pick, when known."
            }
        }),
        &["question"],
    )
}

/// I tool del ruolo. `ask_user` (senza interruttore) segue `complete_task`
/// per i ruoli a cui la tabella dei ruoli lo concede. Quelli dietro un
/// interruttore (`Method::gate`) compaiono solo con l'interruttore acceso in
/// `gates`: i tool del Progetto chiudono l'elenco della sessione e aggiungono
/// `goal` ai suoi task.
pub fn tools_for(role: Role, gates: Gates) -> Vec<Value> {
    let mut tools = match role {
        Role::Session => session_tools(),
        Role::Worker => worker_tools(),
        Role::Reviewer => reviewer_tools(),
        Role::Planner => planner_tools(),
        Role::Assistant => assistant_tools(),
    };
    if Method::AskUser.allows(role) {
        let after = tools.iter().position(|t| t["name"] == "complete_task").map_or(0, |i| i + 1);
        tools.insert(after, ask_user_tool());
    }
    if gates.open(Method::GetProject.gate()) && Method::GetProject.allows(role) {
        add_goal_fields(&mut tools);
        tools.extend(project_tools());
    }
    tools
}

/// Nomi di tutti i tool del plugin, di qualunque ruolo (ordinati, senza doppioni). Quelli
/// dell'assistente non ci sono: la sua sessione non usa il plugin.
pub fn all_tool_names() -> Vec<String> {
    let every_gate = Gates { project: true };
    let mut names: Vec<String> = [Role::Session, Role::Worker, Role::Reviewer, Role::Planner]
        .into_iter()
        .flat_map(|role| tools_for(role, every_gate))
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Istruzioni generali restituite in `initialize`.
pub fn instructions(role: Option<Role>, workspace: Option<&str>, gates: Gates) -> String {
    match role {
        Some(Role::Session) => {
            let mut text = "cli-companion: you may propose tasks for this workspace's queue with propose_tasks. The user \
                accepts or discards them in the app and automated workers deliver them on their own. Never wait for workers \
                or for the decision (no sleep, polling or repeated calls): end your turn. list_tasks, get_task_details, \
                update_task and delete_task inspect and fix the queue (only the user \
                releases standby tasks); get_proposal, update_proposal and discard_proposal correct or drop a pending proposal. Write task texts in the language of the conversation. \
                save_skill, list_skills and delete_skill manage the user's global skills. get_workspace_settings and \
                propose_settings read and propose changes to the workspace settings; the user approves them in the app."
                .to_string();
            if gates.project {
                text.push_str(PROJECT_INSTRUCTIONS);
            }
            if let Some(w) = workspace {
                text.push_str(&format!(" Your workspace: {w}."));
            }
            text
        }
        Some(Role::Worker) => "cli-companion: you are an automated worker. Call get_task first, deliver the work as \
             the delivery steps say and ALWAYS finish with complete_task. If a doubt blocks you, call ask_user and end \
             your turn: the answer arrives in your terminal."
            .to_string(),
        Some(Role::Reviewer) => "cli-companion: you are an automated reviewer. Call get_task first and follow its instructions: verify \
             the integrated result without changing files; on problems call list_tasks, then propose_tasks (fixes + new \
             review: queued at once at the head, dependent tasks wait; `blocks` holds others). ALWAYS finish with complete_task \
             and a verdict. For a user decision, ask in plain text and end your turn."
            .to_string(),
        Some(Role::Planner) => PLANNER_INSTRUCTIONS.to_string(),
        Some(Role::Assistant) => ASSISTANT_INSTRUCTIONS.to_string(),
        None => "cli-companion: tools are only available in cli-companion terminals with the app running.".to_string(),
    }
}
