//! Tool dell'assistente, che comanda l'app in tutti i workspace. I nomi dei progetti e
//! delle sessioni li risolve l'app; cio' che va confermato lo conferma l'utente nell'app.

use super::tool;
use crate::agents::AssistantToolSpec;
use crate::assistant::{MESSAGE_MAX, NAME_MAX};
use crate::automation::AssistantTool;
use serde_json::{json, Value};

/// Istruzioni del server: quelle complete sono le istruzioni di sistema della sessione.
pub(super) const ASSISTANT_INSTRUCTIONS: &str =
    "cli-companion: tools that read and drive the app for its user, across all workspaces.";

const WORKSPACE: &str = "Workspace name as the user said it, or an id from a previous result.";
const SESSION: &str = "Session title as the user said it, or an id from a previous result. Omit it when the user \
    only named the workspace.";
const CONFIRMED: &str = "The app shows it to the user and runs it only if they confirm there.";

fn name(description: &str) -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": NAME_MAX, "description": description })
}

fn text(description: &str) -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": MESSAGE_MAX, "description": description })
}

pub fn assistant_tools() -> Vec<Value> {
    AssistantTool::ALL.into_iter().map(definition).collect()
}

/// Le stesse definizioni, per la sessione di un agente che non passa da questo server.
pub fn assistant_tool_specs() -> Vec<AssistantToolSpec> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    assistant_tools()
        .into_iter()
        .map(|tool| AssistantToolSpec {
            name: text(&tool["name"]),
            description: text(&tool["description"]),
            input_schema: tool["inputSchema"].clone(),
        })
        .collect()
}

fn definition(which: AssistantTool) -> Value {
    let define =
        |description: &str, properties: Value, required: &[&str]| tool(which.name(), description, properties, required);
    match which {
        AssistantTool::Overview => {
            define("All workspaces with their group, queue counts and open sessions.", json!({}), &[])
        }
        AssistantTool::ListWaiting => define(
            "What waits for the user: questions, permissions, proposals, failed tasks, sessions waiting for a reply.",
            json!({}),
            &[],
        ),
        AssistantTool::ListSessions => define(
            "Open agent sessions with their status.",
            json!({ "workspace": name("Only this workspace. Omit for all.") }),
            &[],
        ),
        AssistantTool::ReadSession => define(
            "Status and last reply of a session.",
            json!({ "workspace": name(WORKSPACE), "session": name(SESSION) }),
            &[],
        ),
        AssistantTool::ReadQueue => define(
            "Task queue of a workspace: paused or not, tasks with status, pending proposals.",
            json!({ "workspace": name(WORKSPACE) }),
            &["workspace"],
        ),
        AssistantTool::ReadTask => define(
            "Outcome and report of a task. Without task: the last one that finished.",
            json!({
                "workspace": name("Only this workspace. Omit for all."),
                "task": name("Task title as the user said it, or an id from a previous result.")
            }),
            &[],
        ),
        AssistantTool::GoTo => define(
            "Show a page of the app right away. waiting = what waits for the user.",
            json!({
                "page": {
                    "type": "string",
                    "enum": ["home", "waiting", "terminals", "workspace", "session", "task", "settings"]
                },
                "workspace": name(WORKSPACE),
                "section": {
                    "type": "string",
                    "enum": ["sessions", "tasks", "code"],
                    "description": "Only with page workspace."
                },
                "session": name("Only with page session."),
                "task": name("Only with page task."),
                "settings": {
                    "type": "string",
                    "enum": ["app", "agents", "roles", "workspace"],
                    "description": "Only with page settings. workspace = the settings of the given workspace."
                }
            }),
            &["page"],
        ),
        AssistantTool::InterruptSession => define(
            "Stop what a session's agent is doing, right away.",
            json!({ "workspace": name(WORKSPACE), "session": name(SESSION) }),
            &[],
        ),
        AssistantTool::PauseQueue => define(
            "Pause a task queue right away: running tasks go on, no new one starts.",
            json!({ "workspace": name("Workspace name as the user said it. Omit if the user named none.") }),
            &[],
        ),
        AssistantTool::ResumeQueue => define(
            &format!("Ask to resume a paused task queue. {CONFIRMED}"),
            json!({ "workspace": name("Workspace name as the user said it. Omit if the user named none.") }),
            &[],
        ),
        AssistantTool::RestoreWorkspace => define(
            &format!("Ask to bring an archived workspace back among the active ones. {CONFIRMED}"),
            json!({ "workspace": name("Name as the user said it, or id. Omit if none was named.") }),
            &[],
        ),
        AssistantTool::SendMessage => define(
            &format!("Ask to write a message to a session's agent. {CONFIRMED}"),
            json!({
                "workspace": name(WORKSPACE),
                "session": name(SESSION),
                "text": text("The message for the agent: what the user asked, complete, in the user's language.")
            }),
            &["text"],
        ),
        AssistantTool::AnswerQuestion => define(
            &format!("Ask to answer the open question of a task's worker. {CONFIRMED}"),
            json!({
                "workspace": name(WORKSPACE),
                "task": name("Task title or id. Omit if only one question is open."),
                "text": text("The user's answer.")
            }),
            &["text"],
        ),
        AssistantTool::DecideProposal => define(
            &format!(
                "Ask to accept or discard a pending task proposal. A new decision on the same proposal replaces the one \
                 that still waits for the user. {CONFIRMED}"
            ),
            json!({
                "workspace": name(WORKSPACE),
                "proposal": name("Proposal id from a previous result. Omit if only one is pending."),
                "decision": {
                    "type": "string",
                    "enum": ["accept", "accept_standby", "discard"],
                    "description": "accept = the tasks enter the queue; accept_standby = they wait to be released."
                }
            }),
            &["decision"],
        ),
        AssistantTool::OpenSession => define(
            &format!(
                "Ask to start a new session with the workspace's default launch. Without text its agent starts, and can \
                 be written to, only after the user's first message. {CONFIRMED}"
            ),
            json!({ "workspace": name(WORKSPACE), "text": text("First message for its agent, if any.") }),
            &["workspace"],
        ),
        AssistantTool::OpenIntake => define(
            &format!("Ask to start a Task Intake session, which turns a request into queued tasks. {CONFIRMED}"),
            json!({ "workspace": name(WORKSPACE), "text": text("The request, complete, in the user's language.") }),
            &["workspace", "text"],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le definizioni viaggiano con ogni domanda: restano corte (misurate 7_896).
    const ASSISTANT_TOOLS_CEILING: usize = 7_900;

    #[test]
    fn size_budget_of_the_assistant_tools() {
        let size = serde_json::to_string(&assistant_tools()).unwrap().chars().count();
        assert!(size <= ASSISTANT_TOOLS_CEILING, "assistant tools are {size} chars, ceiling {ASSISTANT_TOOLS_CEILING}");
    }

    #[test]
    fn no_tool_lets_the_model_confirm_or_decide_permissions() {
        for tool in assistant_tools() {
            let mut text = tool.to_string().to_lowercase();
            if tool["name"] == AssistantTool::RestoreWorkspace.name() {
                // Dice com'e' il workspace da ripristinare, non che lo si puo' archiviare.
                text = text.replace("archived", "");
            }
            assert!(tool["inputSchema"]["properties"].get("confirm").is_none(), "{text}");
            for word in ["approve", "trust", "delete", "archive"] {
                assert!(!text.contains(word), "{word}: {text}");
            }
        }
    }

    #[test]
    fn every_tool_that_acts_on_an_agent_says_that_the_user_confirms() {
        use AssistantTool::*;
        for which in
            [ResumeQueue, RestoreWorkspace, SendMessage, AnswerQuestion, DecideProposal, OpenSession, OpenIntake]
        {
            let description = definition(which)["description"].as_str().unwrap().to_string();
            assert!(description.ends_with(CONFIRMED), "{}", which.name());
        }
    }
}
