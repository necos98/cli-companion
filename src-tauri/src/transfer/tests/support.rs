//! Un PC finto: una cartella dati temporanea con i suoi store, e le cartelle che "esistono".

use crate::git::{FolderState, RepoSource, WorkspaceSources};
use crate::platform::{folder_key, TargetKind};
use crate::schedule::{self, Schedule};
use crate::store::JsonStore;
use crate::telegram::TelegramAlerts;
use crate::transfer::apply::{apply, Destination};
use crate::transfer::backup::BACKUPS_DIR;
use crate::transfer::bundle::{self, Opened, Origin, Platform};
use crate::transfer::config::{AppState, Config, Stores};
use crate::transfer::export::{self, Extras};
use crate::transfer::merge::{adapt_to_host, merge, Incoming, LocalExtras, Merged};
use crate::transfer::pending::{self, PendingStore};
use crate::transfer::places::{Host, Place, RootMapping};
use crate::transfer::plan::{checked_mappings, plan, Action, ImportRequest, PlannedWorkspace, WorkspaceChoice};
use crate::workspaces::{Launch, Workspace};
use crate::{agents, bots, dictation, headroom, launch_settings, notify_sounds, user_skills, voice, workspaces};
use chrono::{DateTime, TimeZone, Utc};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const ADDRESS: &str = "https://github.com/octo/app.git";

pub(super) struct Pc {
    pub dir: PathBuf,
    pub host: Host,
    /// Lo stato delle cartelle che non mancano, per chiave.
    pub folders: HashMap<String, FolderState>,
    pub workspaces: workspaces::WorkspaceStore,
    pub pending: PendingStore,
    pub defaults: workspaces::WorkspaceDefaultsStore,
    pub launches: launch_settings::LaunchSettingsStore,
    pub bots: bots::BotSettingsStore,
    pub integrations: JsonStore<agents::IntegrationsState>,
    pub sounds: notify_sounds::NotifySoundsStore,
    pub dictation: dictation::DictationStore,
    pub voice: voice::VoiceStore,
    pub headroom: JsonStore<headroom::HeadroomSettings>,
    pub search: workspaces::ProjectDiscovery,
    pub schedule: RefCell<Schedule>,
    pub alerts: Cell<TelegramAlerts>,
    /// Il salvataggio degli avvisi, l'ultimo passo, fallisce.
    pub alerts_fail: Cell<bool>,
    ids: Cell<usize>,
}

impl Drop for Pc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Pc {
    pub(super) fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("cc-transfer-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self {
            dir,
            host: Host { windows: true, distros: vec!["Ubuntu".into()] },
            folders: HashMap::new(),
            workspaces: Default::default(),
            pending: pending::new_store(),
            defaults: workspaces::new_defaults_store(),
            launches: launch_settings::new_store(),
            bots: bots::new_store(),
            integrations: agents::new_integrations_store(),
            sounds: notify_sounds::new_store(),
            dictation: dictation::new_store(),
            voice: voice::new_store(),
            headroom: headroom::new_store(),
            search: Default::default(),
            schedule: RefCell::default(),
            alerts: Cell::default(),
            alerts_fail: Cell::new(false),
            ids: Cell::new(0),
        }
    }

    /// Lo stesso PC, con queste cartelle gia' presenti.
    pub(super) fn with_folders(mut self, paths: &[&str]) -> Self {
        for path in paths {
            self.folders.insert(folder_key(path), FolderState::Full);
        }
        self
    }

    fn stores(&self) -> Stores<'_> {
        Stores {
            workspaces: self.workspaces.json(),
            pending: &self.pending,
            workspace_defaults: &self.defaults,
            launch_settings: &self.launches,
            bots: &self.bots,
            integrations: &self.integrations,
            notify_sounds: &self.sounds,
            dictation: &self.dictation,
            voice: &self.voice,
            headroom: &self.headroom,
            search_folders: self.search.json(),
        }
    }

    pub(super) fn state(&self) -> AppState {
        self.stores().read(&self.schedule.borrow())
    }

    pub(super) fn add(&self, ws: Workspace) {
        self.edit_workspaces(|list| list.push(ws));
    }

    pub(super) fn edit_workspaces(&self, change: impl FnOnce(&mut Vec<Workspace>)) {
        edit(self.workspaces.json(), &self.dir, change);
    }

    pub(super) fn set_headroom_port(&self, port: u16) {
        edit(&self.headroom, &self.dir, |h| h.port = port);
    }

    /// Un Bot dell'utente, copia del primo.
    pub(super) fn add_role(&self, id: &str, name: &str) {
        let add = |bots: &mut bots::BotsFile| {
            let mut bot = bots.agents[0].clone();
            (bot.id, bot.name, bot.preset) = (id.into(), name.into(), None);
            bots.agents.push(bot);
        };
        edit(&self.bots, &self.dir, add);
    }

    /// La configurazione come si esporta, con `sources` per i repository dei workspace.
    pub(super) fn config(&self, sources: &dyn Fn(&Workspace) -> WorkspaceSources) -> Config {
        let extras = Extras {
            telegram_alerts: self.alerts.get(),
            sounds: notify_sounds::custom_sounds(&self.dir, &self.sounds),
            skills: export::read_skills(&self.dir, &mut Vec::new()),
        };
        export::collect(self.state(), extras, |list| list.iter().map(sources).collect())
    }

    /// Il testo dell'export; ogni workspace ha un repository.
    pub(super) fn export(&self) -> String {
        self.export_with(&|_| cloneable())
    }

    pub(super) fn export_with(&self, sources: &dyn Fn(&Workspace) -> WorkspaceSources) -> String {
        bundle::write(&origin(), &self.config(sources)).unwrap()
    }

    fn open(&self, text: &str) -> Result<Config, String> {
        let Opened { origin, mut config, mut notices } = bundle::read(text.as_bytes())?;
        adapt_to_host(&mut config, origin.platform == Platform::Windows, &self.host, &mut notices);
        Ok(config)
    }

    pub(super) fn plan(&self, text: &str, request: &ImportRequest) -> Result<Vec<PlannedWorkspace>, String> {
        self.plan_config(&self.open(text)?, request)
    }

    fn plan_config(&self, config: &Config, request: &ImportRequest) -> Result<Vec<PlannedWorkspace>, String> {
        let folders = &self.folders;
        let probe = |ws: &Workspace| Ok(folders.get(&folder_key(&ws.path)).copied().unwrap_or(FolderState::Missing));
        plan(config, request, &self.workspaces.all(), &self.host, &probe)
    }

    /// Importa `text` come fa il comando.
    pub(super) fn import(&self, text: &str, request: &ImportRequest) -> Result<Merged, String> {
        let config = self.open(text)?;
        let plan = self.plan_config(&config, request)?;
        let skills = user_skills::list(&user_skills::store_dir(&self.dir)).unwrap();
        let local =
            LocalExtras { skills: skills.into_iter().map(|s| s.name).collect(), telegram_alerts: self.alerts.get() };
        let mappings = checked_mappings(&request.mappings)?;
        let incoming =
            Incoming { config: &config, plan: &plan, mappings: &mappings, replace: request.replace, host: &self.host };
        let current = self.state();
        let mut new_id = || {
            self.ids.set(self.ids.get() + 1);
            format!("ws-new-{}", self.ids.get())
        };
        let merged = merge(&current, &local, &incoming, &mut new_id)?;
        self.apply(&current, &merged)?;
        *self.schedule.borrow_mut() = merged.next.schedule.clone();
        Ok(merged)
    }

    pub(super) fn apply(&self, current: &AppState, merged: &Merged) -> Result<PathBuf, String> {
        let set_telegram_alerts = |alerts| {
            if self.alerts_fail.get() {
                return Err("disco pieno".to_string());
            }
            self.alerts.set(alerts);
            Ok(())
        };
        let stores = self.stores();
        let destination = Destination { dir: &self.dir, stores: &stores, set_telegram_alerts: &set_telegram_alerts };
        apply(&destination, current, merged, now())
    }

    /// Rilegge tutto dal disco, come un nuovo avvio.
    pub(super) fn restarted(&self) -> AppState {
        let fresh = Self::new();
        fresh.stores().reload(&self.dir);
        *fresh.schedule.borrow_mut() = schedule::load_schedule(&self.dir);
        fresh.state()
    }

    /// Ogni file della cartella dati, tranne le copie di sicurezza.
    pub(super) fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut found = BTreeMap::new();
        collect(&self.dir, "", &mut found);
        found
    }
}

fn collect(dir: &Path, prefix: &str, found: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if name == BACKUPS_DIR {
            continue;
        }
        if entry.path().is_dir() {
            collect(&entry.path(), &format!("{name}/"), found);
        } else {
            found.insert(name, std::fs::read(entry.path()).unwrap());
        }
    }
}

/// Cambia uno store e lo salva.
pub(super) fn edit<T>(store: &JsonStore<T>, dir: &Path, change: impl FnOnce(&mut T))
where
    T: Serialize + DeserializeOwned + Default + Clone,
{
    let apply = |value: &mut T| {
        change(value);
        Ok(())
    };
    store.update(dir, apply).unwrap();
}

pub(super) fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap()
}

fn origin() -> Origin {
    Origin { app_version: "1.0.0".into(), created_at: now().timestamp_millis(), platform: Platform::Windows }
}

pub(super) fn cloneable() -> WorkspaceSources {
    let source = RepoSource { repo: ".".into(), address: ADDRESS.into(), branch: Some("main".into()) };
    WorkspaceSources { repositories: vec![source], manual: Vec::new() }
}

pub(super) fn workspace(id: &str, path: &str) -> Workspace {
    let name = path.rsplit(['\\', '/']).find(|part| !part.is_empty()).unwrap_or(path).to_string();
    let mut ws = Workspace::new(id.into(), name, TargetKind::Windows, path.into());
    ws.created_at = 1_700_000_000_000;
    ws.launches = vec![Launch { id: format!("ln-{id}"), name: "Dev".into(), command: "npm run dev".into() }];
    ws
}

pub(super) fn wsl_workspace(id: &str, distro: &str, path: &str) -> Workspace {
    let mut ws = workspace(id, path);
    ws.kind = TargetKind::Wsl;
    ws.distro = Some(distro.into());
    ws
}

pub(super) fn replacing() -> ImportRequest {
    ImportRequest { replace: true, ..ImportRequest::default() }
}

pub(super) fn mapping(from: &str, to: &str) -> RootMapping {
    RootMapping { from: Place::local(from.into()), to: Place::local(to.into()) }
}

pub(super) fn choose(id: &str, action: Action) -> WorkspaceChoice {
    WorkspaceChoice { id: id.into(), place: None, action: Some(action) }
}
