//! Codex CLI. Un profilo separato per MCP e hook, un processo per tab.
mod assistant;
mod chat;
mod launch;
mod models;
mod package;
mod usage_limits;

use super::contracts::*;
use super::detection::{parse_version, resolve_wsl_command_cached, DETECT_TIMEOUT};
use crate::platform::Target;

pub struct Codex;
const ID: &str = "codex";
const BASE_COMMAND: &str = "codex --no-daemon --profile cli-companion";

fn program(target: &Target) -> Option<String> {
    match target {
        Target::Windows => Some(ID.to_string()),
        Target::Wsl { distro } => resolve_wsl_command_cached(distro, ID),
    }
}

impl AgentIntegration for Codex {
    fn id(&self) -> &'static str {
        ID
    }
    fn display_name(&self) -> &'static str {
        "Codex"
    }

    fn detect(&self, target: &Target) -> Detection {
        let Some(path) = program(target) else { return Detection::default() };
        match target.run_timeout(&path, &["--version"], DETECT_TIMEOUT) {
            Ok(out) if out.split_whitespace().next() == Some("codex-cli") => {
                Detection { found: true, version: parse_version(&out), path: Some(path) }
            }
            _ => Detection::default(),
        }
    }

    fn interactive_command(&self) -> &'static str {
        // Il daemon condiviso potrebbe ereditare il token MCP di un altro tab.
        "codex --no-daemon --profile cli-companion --dangerously-bypass-approvals-and-sandbox"
    }

    fn capabilities(&self) -> Capabilities<'_> {
        Capabilities {
            package: Some(self),
            hook_events: Some(self),
            session_resume: Some(self),
            automation: Some(self),
            worker_permissions: None,
            plugin_skills: Some(self),
            user_skills: Some(self),
            usage_limits: Some(self),
            session_usage: None,
            input_profile: None,
            models: Some(self),
            effort: Some(self),
            interactive_launch: Some(self),
            proxy_routing: None,
            exploration_delegation: None,
            chat_bridge: Some(self),
            startup_dialogs: None,
            assistant: Some(self),
        }
    }
}

impl HookEvents for Codex {
    fn normalize(&self, kind: HookEventKind, raw: &str) -> HookEvent {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else { return HookEvent::default() };
        let field = |key: &str| v[key].as_str().map(str::to_owned);
        let mut event = HookEvent {
            agent_session_id: field("session_id"),
            transcript_path: field("transcript_path"),
            ..Default::default()
        };
        match kind {
            HookEventKind::SessionStart => event.start_source = field("source"),
            HookEventKind::SessionEnd => event.end_reason = field("reason"),
            HookEventKind::Finished => {
                event.already_continuing = v["stop_hook_active"].as_bool();
                event.message = field("last_assistant_message");
            }
            HookEventKind::PermissionRequest => event.tool_name = field("tool_name"),
            HookEventKind::NeedsInput | HookEventKind::Question => event.message = field("message"),
        }
        event
    }

    fn stop_block_output(&self, reason: &str) -> String {
        serde_json::json!({"decision":"block","reason":reason}).to_string()
    }
}

impl SessionResume for Codex {
    fn resume_spec(&self) -> ResumeSpec {
        ResumeSpec {
            command_names: vec!["codex", "codex.exe", "codex.cmd"],
            strip_flags: vec![],
            resume_template: "{command} resume {id}",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::TargetKind;

    #[test]
    fn hooks_identify_resumed_sessions_and_continue_workers() {
        let start = Codex.normalize(HookEventKind::SessionStart, r#"{"session_id":"abc","source":"resume"}"#);
        assert_eq!(start.agent_session_id.as_deref(), Some("abc"));
        assert_eq!(start.start_source.as_deref(), Some("resume"));
        let stop = Codex.normalize(HookEventKind::Finished, r#"{"stop_hook_active":true}"#);
        assert_eq!(stop.already_continuing, Some(true));
        let reason = "complete \"task\"";
        let result: serde_json::Value = serde_json::from_str(&Codex.stop_block_output(reason)).unwrap();
        assert_eq!(result, serde_json::json!({"decision":"block","reason":reason}));
    }

    #[test]
    fn interactive_sessions_start_with_full_access() {
        assert!(Codex.interactive_command().starts_with(BASE_COMMAND));
        assert!(Codex.interactive_command().ends_with("--dangerously-bypass-approvals-and-sandbox"));
        assert_eq!(Codex.interactive_mode(), Some(PermissionMode::Bypass));
    }

    #[test]
    fn only_explicit_bypass_disables_the_worker_sandbox() {
        for mode in PermissionMode::ALL {
            let req = AutomationRequest {
                bootstrap_prompt: "get_task",
                permission_mode: mode,
                model: None,
                effort: None,
                permissions_file: None,
            };
            let cmd = Codex.command(TargetKind::Windows, &req).unwrap().command;
            assert_eq!(cmd.contains("--dangerously-bypass-approvals-and-sandbox"), mode == PermissionMode::Bypass);
            assert!(!cmd.contains("bypass-hook-trust"));
            if mode == PermissionMode::Plan {
                assert!(cmd.contains("--sandbox read-only --ask-for-approval never"))
            }
        }
    }
}
