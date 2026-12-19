//! La configurazione dell'app: gli store che la contengono e le due forme in cui la si tratta,
//! quella corrente (`AppState`) e quella letta da un export (`Config`).

use super::pending::PendingWorkspace;
use crate::agents::IntegrationsState;
use crate::bots::BotsFile;
use crate::dictation::DictationSettings;
use crate::git::WorkspaceSources;
use crate::headroom::HeadroomSettings;
use crate::launch_settings::LaunchSettings;
use crate::notify_sounds::{NotifySoundKind, NotifySounds};
use crate::schedule::Schedule;
use crate::store::JsonStore;
use crate::telegram::TelegramAlerts;
use crate::user_skills::SkillInput;
use crate::voice::VoiceSettings;
use crate::workspaces::{SavedFolders, Workspace, WorkspaceDefaults};
use std::collections::BTreeMap;

/// Un suono personalizzato con i suoi byte.
pub(super) type CustomSounds = Vec<(NotifySoundKind, Vec<u8>)>;

/// Gli store dei file di configurazione. Le fasce orarie le tiene lo scheduler (`AutomationState`).
pub(super) struct Stores<'a> {
    pub workspaces: &'a JsonStore<Vec<Workspace>>,
    pub pending: &'a JsonStore<Vec<PendingWorkspace>>,
    pub workspace_defaults: &'a JsonStore<WorkspaceDefaults>,
    pub launch_settings: &'a JsonStore<LaunchSettings>,
    pub bots: &'a JsonStore<BotsFile>,
    pub integrations: &'a JsonStore<IntegrationsState>,
    pub notify_sounds: &'a JsonStore<NotifySounds>,
    pub dictation: &'a JsonStore<DictationSettings>,
    pub voice: &'a JsonStore<VoiceSettings>,
    pub headroom: &'a JsonStore<HeadroomSettings>,
    pub search_folders: &'a JsonStore<SavedFolders>,
}

/// La configurazione di questo PC in un certo momento.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct AppState {
    pub workspaces: Vec<Workspace>,
    pub pending: Vec<PendingWorkspace>,
    pub workspace_defaults: WorkspaceDefaults,
    pub launch_settings: LaunchSettings,
    pub bots: BotsFile,
    pub integrations: IntegrationsState,
    pub schedule: Schedule,
    pub notify_sounds: NotifySounds,
    pub dictation: DictationSettings,
    pub voice: VoiceSettings,
    pub headroom: HeadroomSettings,
    pub search_folders: SavedFolders,
}

impl Stores<'_> {
    pub(super) fn read(&self, schedule: &Schedule) -> AppState {
        AppState {
            workspaces: self.workspaces.get(),
            pending: self.pending.get(),
            workspace_defaults: self.workspace_defaults.get(),
            launch_settings: self.launch_settings.get(),
            bots: self.bots.get(),
            integrations: self.integrations.get(),
            schedule: schedule.clone(),
            notify_sounds: self.notify_sounds.get(),
            dictation: self.dictation.get(),
            voice: self.voice.get(),
            headroom: self.headroom.get(),
            search_folders: self.search_folders.get(),
        }
    }
}

/// La configurazione di un export. `None`: il file non ne parla, e qui non cambia.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Config {
    pub workspaces: Vec<Workspace>,
    /// Da dove riscaricare i repository, per id di workspace.
    pub sources: BTreeMap<String, WorkspaceSources>,
    pub workspace_defaults: Option<WorkspaceDefaults>,
    pub launch_settings: Option<LaunchSettings>,
    pub bots: Option<BotsFile>,
    pub integrations: Option<IntegrationsState>,
    pub schedule: Option<Schedule>,
    pub notify_sounds: Option<NotifySounds>,
    pub sounds: CustomSounds,
    pub dictation: Option<DictationSettings>,
    pub voice: Option<VoiceSettings>,
    pub headroom: Option<HeadroomSettings>,
    pub search_folders: Option<SavedFolders>,
    pub telegram_alerts: Option<TelegramAlerts>,
    pub skills: Vec<SkillInput>,
}

impl Config {
    pub(super) fn sources_of(&self, workspace_id: &str) -> WorkspaceSources {
        self.sources.get(workspace_id).cloned().unwrap_or_default()
    }
}
