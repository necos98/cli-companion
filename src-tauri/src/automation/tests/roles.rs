//! Il controllo d'accesso di `dispatch` segue la tabella di `roles`: ogni
//! coppia metodo/ruolo vietata viene rifiutata col messaggio del suo ruolo.

use super::plan::started_plan;
use super::review::{reviewer, session_of_done};
use super::*;

const RESERVED: &str = "is reserved for automated sessions";
const NOT_AVAILABLE: &str = "is not available to automated sessions";
const ASSISTANT_ONLY: &str = "is reserved for the assistant";
const NOT_FOR_THE_ASSISTANT: &str = "is not available to the assistant";

/// L'assistente finto: ripete lo strumento chiamato.
struct Echo;

impl AssistantDesk for Echo {
    fn call(&self, _: &str, tool: AssistantTool, _: &Value) -> Result<Value, String> {
        Ok(json!(tool.name()))
    }
}

/// Un chiamante per ogni ruolo, sulla stessa board: l'Intake, il worker del
/// task `a` (concluso, ma ancora un worker per `dispatch`), il revisore, il
/// pianificatore e l'assistente.
fn callers() -> (AutomationState, FakeHost, [(Role, String); 5]) {
    let (st, h, reviewer_tab) = reviewer(DeliveryMode::LocalMerge, true);
    let worker_tab = session_of_done(&st, &h);
    let (_, planner_tab) = started_plan(&st, &h);
    st.assistant.set(Arc::new(Echo));
    // Resta valida per tutto il test.
    let assistant = std::mem::ManuallyDrop::new(st.issue_assistant_credential().unwrap());
    let callers = [
        (Role::Session, INTAKE.to_string()),
        (Role::Worker, worker_tab),
        (Role::Reviewer, reviewer_tab),
        (Role::Planner, planner_tab),
        (Role::Assistant, assistant.session().to_string()),
    ];
    (st, h, callers)
}

/// Messaggio atteso quando `role` chiama `method` e la tabella lo vieta.
fn rejection(method: Method, role: Role) -> String {
    let suffix = match role {
        _ if matches!(method, Method::Assistant(_)) => ASSISTANT_ONLY,
        Role::Session => RESERVED,
        Role::Assistant => NOT_FOR_THE_ASSISTANT,
        Role::Worker | Role::Reviewer | Role::Planner => NOT_AVAILABLE,
    };
    format!("{} {suffix}", method.name())
}

#[test]
fn every_role_is_rejected_on_the_methods_the_table_forbids() {
    let (st, h, callers) = callers();
    for (role, tab) in &callers {
        for method in Method::ALL {
            let result = call(&st, &h, tab, method.name(), json!({}));
            if method.allows(*role) {
                // Puo' fallire per i parametri o lo stato, non per il ruolo.
                if let Err(e) = result {
                    for gate in [RESERVED, NOT_AVAILABLE, ASSISTANT_ONLY, NOT_FOR_THE_ASSISTANT, "unknown method"] {
                        assert!(!e.contains(gate), "{} / {}: {e}", role.as_str(), method.name());
                    }
                }
            } else {
                assert_eq!(result, Err(rejection(method, *role)), "{} / {}", role.as_str(), method.name());
            }
        }
    }
}

#[test]
fn whoami_names_the_real_os_and_shell_of_the_workspace() {
    let (st, h, callers) = callers();
    let tab = &callers.iter().find(|(r, _)| *r == Role::Session).unwrap().1;
    let w = call(&st, &h, tab, "whoami", json!({})).unwrap()["workspace"].clone();
    // Il target locale resta `kind: "windows"` nei dati: l'agente sente il sistema vero.
    let (os, shell) = if cfg!(windows) {
        ("windows", "cmd")
    } else if cfg!(target_os = "macos") {
        ("macos", "sh")
    } else {
        ("linux", "sh")
    };
    assert_eq!((w["kind"].as_str(), w["shell"].as_str()), (Some(os), Some(shell)));
}

#[test]
fn the_callers_have_the_role_they_stand_for() {
    let (st, h, callers) = callers();
    for (role, tab) in &callers {
        let me = call(&st, &h, tab, "whoami", json!({})).unwrap();
        assert_eq!(me["role"], role.as_str(), "{tab}");
        // Solo la sessione normale porta il suo workspace.
        assert_eq!(me.get("workspace").is_some(), *role == Role::Session, "{tab}");
    }
}

#[test]
fn an_unknown_method_is_unknown_for_every_role() {
    let (st, h, callers) = callers();
    for (role, tab) in &callers {
        let e = call(&st, &h, tab, "get_events", json!({})).unwrap_err();
        assert_eq!(e, "unknown method: get_events", "{}", role.as_str());
    }
}

#[test]
fn params_are_checked_before_the_method() {
    let (st, h, callers) = callers();
    for (role, tab) in &callers {
        for method in ["get_events", "list_tasks", "get_task"] {
            let e = call(&st, &h, tab, method, json!([1])).unwrap_err();
            assert_eq!(e, "params must be an object", "{} / {method}", role.as_str());
        }
    }
}
