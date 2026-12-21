//! Sessione dell'assistente finta. Le righe sono parole: `ready`, `start`, `text <pezzo>`,
//! `tools <nome> <nome>`, `call <id> <nome>`, `reply <riga>`, `trouble <quale>`, `end`, `fail`.

use super::testing::{FakeIntegration, Flaw};
use crate::agents::contracts::{
    AssistantDialogue, AssistantRuntime, AssistantSetup, AssistantSignal, AssistantToolCall, AssistantToolSpec,
    AssistantTrouble,
};
use serde_json::json;
use std::path::Path;
use std::process::Command;

pub const FAKE_OPENING: &str = "open";
pub const FAKE_INTERRUPT: &str = "interrupt";
pub const FAKE_QUESTION: &str = "ask ";
pub const FAKE_FAREWELL: &str = "bye";

/// Una sessione con due strumenti, i cui file stanno in `dir`.
pub fn assistant_setup(dir: &Path) -> AssistantSetup {
    let tool = |name: &str| AssistantToolSpec {
        name: name.into(),
        description: format!("What {name} does"),
        input_schema: json!({ "type": "object", "properties": {} }),
    };
    AssistantSetup {
        exe: "C:/Program Files/cli-companion/cli-companion.exe".into(),
        tools: vec![tool("overview"), tool("go_to")],
        instructions: "Line one\nLine two".into(),
        files_dir: dir.to_path_buf(),
        work_dir: dir.join("empty"),
    }
}

impl AssistantRuntime for FakeIntegration {
    fn prepare(&self, setup: &AssistantSetup) -> Result<Command, String> {
        let mut command = Command::new(self.id);
        command.args(setup.tool_names());
        Ok(command)
    }

    fn dialogue(&self, setup: &AssistantSetup) -> Box<dyn AssistantDialogue> {
        let splits_lines = self.flaw == Some(Flaw::AssistantSplitsLines);
        Box::new(FakeDialogue { tools: setup.tool_names(), splits_lines })
    }
}

struct FakeDialogue {
    tools: Vec<String>,
    splits_lines: bool,
}

impl AssistantDialogue for FakeDialogue {
    fn opening(&mut self) -> Vec<String> {
        vec![FAKE_OPENING.to_string()]
    }

    fn question(&mut self, text: &str) -> String {
        // Una riga sola, come chiede il contratto.
        let text = if self.splits_lines { text.into() } else { text.replace(['\n', '\r'], " ") };
        format!("{FAKE_QUESTION}{text}")
    }

    fn interrupt(&mut self) -> Option<String> {
        Some(FAKE_INTERRUPT.to_string())
    }

    fn tool_answer(&mut self, call: &str, outcome: Result<&str, &str>) -> Option<String> {
        let (Ok(text) | Err(text)) = outcome;
        let word = if outcome.is_ok() { "ok" } else { "error" };
        Some(format!("answer {call} {word} {}", text.replace(['\n', '\r'], " ")))
    }

    fn farewell(&mut self) -> Vec<String> {
        vec![FAKE_FAREWELL.to_string()]
    }

    fn read(&mut self, line: &str) -> Vec<AssistantSignal> {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "ready" => vec![AssistantSignal::Ready],
            "start" => vec![AssistantSignal::TextStarted],
            "text" => vec![AssistantSignal::Text(rest.to_string())],
            "reply" => vec![AssistantSignal::Send(rest.to_string())],
            "tools" => vec![AssistantSignal::of_tools(Some(&rest.split(' ').collect::<Vec<_>>()), &self.tools)],
            "call" => {
                let (id, name) = rest.split_once(' ').unwrap_or((rest, ""));
                vec![AssistantSignal::ToolCalled(AssistantToolCall {
                    id: id.into(),
                    name: name.into(),
                    arguments: json!({}),
                })]
            }
            "trouble" => vec![AssistantSignal::Trouble(match rest {
                "signed-out" => AssistantTrouble::SignedOut,
                "limit" => AssistantTrouble::LimitReached { resets_at: Some(1_797_652_800) },
                "tools" => AssistantTrouble::MissingTools,
                "outdated" => AssistantTrouble::Outdated,
                _ => AssistantTrouble::ServiceUnavailable,
            })],
            "end" => vec![AssistantSignal::TurnEnded { failed: false }],
            "fail" => vec![AssistantSignal::TurnEnded { failed: true }],
            _ => Vec::new(),
        }
    }
}
