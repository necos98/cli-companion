//! L'elenco dei contratti dichiarati da un'integrazione.

use super::{
    AssistantRuntime, ChatBridge, EffortLevels, ExplorationDelegation, HookEvents, InputProfileSource,
    IntegrationPackage, InteractiveLauncher, ModelCatalog, PluginSkills, ProxyRouting, SessionResume,
    SessionUsageReader, StartupDialogs, UsageLimits, UserSkills, WorkerAutomation, WorkerPermissions,
};
use serde::Serialize;
use ts_rs::TS;

/// Contratti implementati da un'integrazione (`None` = non li dichiara).
/// Niente `Default`: ogni integrazione elenca tutti i campi, quindi un nuovo
/// contratto la obbliga a decidere.
#[derive(Clone, Copy)]
pub struct Capabilities<'a> {
    pub package: Option<&'a dyn IntegrationPackage>,
    pub hook_events: Option<&'a dyn HookEvents>,
    pub session_resume: Option<&'a dyn SessionResume>,
    pub automation: Option<&'a dyn WorkerAutomation>,
    pub worker_permissions: Option<&'a dyn WorkerPermissions>,
    pub plugin_skills: Option<&'a dyn PluginSkills>,
    pub user_skills: Option<&'a dyn UserSkills>,
    pub usage_limits: Option<&'a dyn UsageLimits>,
    pub session_usage: Option<&'a dyn SessionUsageReader>,
    pub input_profile: Option<&'a dyn InputProfileSource>,
    pub models: Option<&'a dyn ModelCatalog>,
    pub effort: Option<&'a dyn EffortLevels>,
    pub interactive_launch: Option<&'a dyn InteractiveLauncher>,
    pub proxy_routing: Option<&'a dyn ProxyRouting>,
    pub exploration_delegation: Option<&'a dyn ExplorationDelegation>,
    pub chat_bridge: Option<&'a dyn ChatBridge>,
    pub startup_dialogs: Option<&'a dyn StartupDialogs>,
    pub assistant: Option<&'a dyn AssistantRuntime>,
}

/// Nome di un contratto, come lo vede il frontend (kebab-case).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Capability {
    Package,
    HookEvents,
    SessionResume,
    Automation,
    WorkerPermissions,
    PluginSkills,
    UserSkills,
    UsageLimits,
    SessionUsage,
    InputProfile,
    Models,
    Effort,
    InteractiveLaunch,
    ProxyRouting,
    ExplorationDelegation,
    ChatBridge,
    StartupDialogs,
    Assistant,
}

impl Capabilities<'_> {
    /// Contratti dichiarati, nell'ordine dei campi. La destrutturazione e'
    /// esaustiva (niente `..`): un nuovo campo non compila finche' non e' qui.
    pub fn declared(&self) -> Vec<Capability> {
        let Capabilities {
            package,
            hook_events,
            session_resume,
            automation,
            worker_permissions,
            plugin_skills,
            user_skills,
            usage_limits,
            session_usage,
            input_profile,
            models,
            effort,
            interactive_launch,
            proxy_routing,
            exploration_delegation,
            chat_bridge,
            startup_dialogs,
            assistant,
        } = self;
        [
            (package.is_some(), Capability::Package),
            (hook_events.is_some(), Capability::HookEvents),
            (session_resume.is_some(), Capability::SessionResume),
            (automation.is_some(), Capability::Automation),
            (worker_permissions.is_some(), Capability::WorkerPermissions),
            (plugin_skills.is_some(), Capability::PluginSkills),
            (user_skills.is_some(), Capability::UserSkills),
            (usage_limits.is_some(), Capability::UsageLimits),
            (session_usage.is_some(), Capability::SessionUsage),
            (input_profile.is_some(), Capability::InputProfile),
            (models.is_some(), Capability::Models),
            (effort.is_some(), Capability::Effort),
            (interactive_launch.is_some(), Capability::InteractiveLaunch),
            (proxy_routing.is_some(), Capability::ProxyRouting),
            (exploration_delegation.is_some(), Capability::ExplorationDelegation),
            (chat_bridge.is_some(), Capability::ChatBridge),
            (startup_dialogs.is_some(), Capability::StartupDialogs),
            (assistant.is_some(), Capability::Assistant),
        ]
        .into_iter()
        .filter_map(|(on, capability)| on.then_some(capability))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_serialize_kebab_case() {
        let json = |c| serde_json::to_value(c).unwrap();
        assert_eq!(json(Capability::Package), "package");
        assert_eq!(json(Capability::HookEvents), "hook-events");
        assert_eq!(json(Capability::SessionResume), "session-resume");
        assert_eq!(json(Capability::Automation), "automation");
        assert_eq!(json(Capability::WorkerPermissions), "worker-permissions");
        assert_eq!(json(Capability::PluginSkills), "plugin-skills");
        assert_eq!(json(Capability::UserSkills), "user-skills");
        assert_eq!(json(Capability::UsageLimits), "usage-limits");
        assert_eq!(json(Capability::SessionUsage), "session-usage");
        assert_eq!(json(Capability::InputProfile), "input-profile");
        assert_eq!(json(Capability::Models), "models");
        assert_eq!(json(Capability::Effort), "effort");
        assert_eq!(json(Capability::InteractiveLaunch), "interactive-launch");
        assert_eq!(json(Capability::ProxyRouting), "proxy-routing");
        assert_eq!(json(Capability::ExplorationDelegation), "exploration-delegation");
        assert_eq!(json(Capability::ChatBridge), "chat-bridge");
        assert_eq!(json(Capability::StartupDialogs), "startup-dialogs");
        assert_eq!(json(Capability::Assistant), "assistant");
    }

    #[test]
    fn declared_is_empty_without_contracts() {
        let none = Capabilities {
            package: None,
            hook_events: None,
            session_resume: None,
            automation: None,
            worker_permissions: None,
            plugin_skills: None,
            user_skills: None,
            usage_limits: None,
            session_usage: None,
            input_profile: None,
            models: None,
            effort: None,
            interactive_launch: None,
            proxy_routing: None,
            exploration_delegation: None,
            chat_bridge: None,
            startup_dialogs: None,
            assistant: None,
        };
        assert!(none.declared().is_empty());
    }
}
