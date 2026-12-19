//! Sessione dell'assistente finta. Le righe sono parole: `ready`, `start`, `text <pezzo>`,
//! `tools <nome> <nome>`, `trouble <quale>`, `end`, `fail`.

use super::testing::{FakeIntegration, Flaw};
use crate::agents::contracts::{AssistantRuntime, AssistantSetup, AssistantSignal, AssistantTrouble};
use std::process::Command;

pub const FAKE_OPENING: &str = "open";
pub const FAKE_INTERRUPT: &str = "interrupt";
pub const FAKE_QUESTION: &str = "ask ";

impl AssistantRuntime for FakeIntegration {
    fn prepare(&self, setup: &AssistantSetup) -> Result<Command, String> {
        let mut command = Command::new(self.id);
        command.args(&setup.tools);
        Ok(command)
    }

    fn opening(&self) -> Vec<String> {
        vec![FAKE_OPENING.to_string()]
    }

    fn question(&self, text: &str) -> String {
        // Una riga sola, come chiede il contratto.
        let text =
            if self.flaw == Some(Flaw::AssistantSplitsLines) { text.into() } else { text.replace(['\n', '\r'], " ") };
        format!("{FAKE_QUESTION}{text}")
    }

    fn interrupt(&self) -> String {
        FAKE_INTERRUPT.to_string()
    }

    fn read(&self, line: &str, tools: &[String]) -> Vec<AssistantSignal> {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "ready" => vec![AssistantSignal::Ready],
            "start" => vec![AssistantSignal::TextStarted],
            "text" => vec![AssistantSignal::Text(rest.to_string())],
            "tools" if rest.split(' ').any(|name| !tools.iter().any(|tool| tool == name)) => {
                vec![AssistantSignal::Trouble(AssistantTrouble::UnexpectedTools)]
            }
            "tools" => vec![AssistantSignal::ToolsVerified],
            "trouble" => vec![AssistantSignal::Trouble(match rest {
                "signed-out" => AssistantTrouble::SignedOut,
                "limit" => AssistantTrouble::LimitReached { resets_at: Some(1_797_652_800) },
                "tools" => AssistantTrouble::MissingTools,
                _ => AssistantTrouble::ServiceUnavailable,
            })],
            "end" => vec![AssistantSignal::TurnEnded { failed: false }],
            "fail" => vec![AssistantSignal::TurnEnded { failed: true }],
            _ => Vec::new(),
        }
    }
}
