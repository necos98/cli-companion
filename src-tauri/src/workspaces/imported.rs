//! Workspace letti dall'export di un altro PC: il file non e' fidato, quindi ogni valore passa
//! dagli stessi controlli di quando lo si imposta a mano. Gli errori dicono quale workspace, mai il
//! valore rifiutato. La cartella la decide `transfer`.

use super::model::{Launch, Workspace};
use super::validate::{
    normalize_agent_worker, normalize_group_name, normalize_rules, normalize_shell, repo_config_key, validate_launch,
};
use super::worker_settings::WorkerSettings;
use crate::agents::registry;
use crate::platform::{is_valid_distro_name, TargetKind};
use crate::validate::{clip, valid_workspace_id, ValidationError};
use std::collections::{BTreeMap, HashSet};

/// Lunghezza massima di un nome o di un id importato (in caratteri).
const MAX_LABEL_LEN: usize = 300;
/// Avvii e repository configurati al massimo in un workspace.
const MAX_ENTRIES: usize = 500;

/// Un workspace valido e cio' che di lui non vale in questa versione dell'app.
#[derive(Debug)]
pub(crate) struct CheckedWorkspace {
    pub workspace: Workspace,
    pub notices: Vec<String>,
}

/// Il workspace con ogni valore normalizzato, o perche' il file non e' accettabile. Un agente che
/// questa versione non conosce non e' un errore: si toglie e lo si dice.
pub(crate) fn checked_workspace(ws: Workspace) -> Result<CheckedWorkspace, String> {
    let label = clip(&ws.name);
    check(ws).map_err(|e| format!("workspace “{label}”: {e}"))
}

fn check(mut ws: Workspace) -> Result<CheckedWorkspace, String> {
    let mut notices = Vec::new();
    if !valid_id(&ws.id) {
        return Err("id non valido".to_string());
    }
    ws.name = ws.name.trim().to_string();
    if ws.name.is_empty() || ws.name.chars().count() > MAX_LABEL_LEN || ws.name.chars().any(char::is_control) {
        return Err("nome non valido".to_string());
    }
    ws.distro = match ws.kind {
        TargetKind::Windows => None,
        TargetKind::Wsl => {
            let distro = ws.distro.filter(|d| !d.trim().is_empty() && is_valid_distro_name(d));
            Some(distro.ok_or("distro WSL mancante o non valida")?)
        }
    };
    ws.created_at = ws.created_at.max(0);
    ws.shell = normalize_shell(ws.shell)?;
    ws.group = match ws.group.filter(|g| !g.trim().is_empty()) {
        Some(group) => Some(normalize_group_name(&group)?),
        None => None,
    };
    ws.launches = checked_launches(ws.launches)?;
    if ws.default_launch.as_deref().is_some_and(|id| id.chars().count() > MAX_LABEL_LEN) {
        return Err("avvio predefinito non valido".to_string());
    }
    ws.agent = ws.agent.filter(|id| known_agent(id, &ws.name, &mut notices));
    ws.worker = checked_worker(ws.worker, &ws.name, &mut notices)?;
    ws.delivery = ws.delivery.normalized();
    if ws.repos.len() > MAX_ENTRIES {
        return Err("troppi repository configurati".to_string());
    }
    let mut repos = BTreeMap::new();
    for (repo, config) in ws.repos {
        let checked = repo_config_key(&repo).and_then(|key| Ok((key, config.normalized()?)));
        let (key, config) = checked.map_err(ValidationError::without_value)?;
        repos.insert(key, config);
    }
    ws.repos = repos;
    Ok(CheckedWorkspace { workspace: ws, notices })
}

fn valid_id(id: &str) -> bool {
    valid_workspace_id(id) && id.len() <= MAX_LABEL_LEN
}

fn checked_launches(launches: Vec<Launch>) -> Result<Vec<Launch>, String> {
    if launches.len() > MAX_ENTRIES {
        return Err("troppi avvii".to_string());
    }
    let mut ids = HashSet::new();
    let mut checked = Vec::with_capacity(launches.len());
    for launch in launches {
        if !valid_id(&launch.id) || !ids.insert(launch.id.clone()) {
            return Err("un avvio ha un id non valido o ripetuto".to_string());
        }
        let (name, command) = validate_launch(&launch.name, &launch.command)?;
        checked.push(Launch { id: launch.id, name, command });
    }
    Ok(checked)
}

fn checked_worker(worker: WorkerSettings, name: &str, notices: &mut Vec<String>) -> Result<WorkerSettings, String> {
    let mut checked = WorkerSettings {
        permission: worker.permission,
        rules: normalize_rules(&worker.rules)?,
        agents: BTreeMap::new(),
    };
    for (id, settings) in worker.agents {
        if known_agent(&id, name, notices) {
            checked
                .agents
                .insert(id.clone(), normalize_agent_worker(&id, settings).map_err(ValidationError::without_value)?);
        }
    }
    Ok(checked)
}

fn known_agent(id: &str, workspace: &str, notices: &mut Vec<String>) -> bool {
    let known = registry::find(id).is_ok();
    if !known {
        notices.push(format!(
            "{workspace}: l'agente “{}” non c'è in questa versione, le sue impostazioni non si importano",
            clip(id)
        ));
    }
    known
}

/// Porta in `ws` le impostazioni di `source`. Cio' che lega il workspace a questo PC (id, cartella,
/// archiviazione, data) resta suo; la shell si copia solo fra ambienti dello stesso tipo.
pub(crate) fn copy_settings(ws: &mut Workspace, source: &Workspace) {
    let Workspace {
        id: _,
        kind,
        path: _,
        distro: _,
        created_at: _,
        archived: _,
        name,
        shell,
        launches,
        agent,
        worker,
        delivery,
        use_schedule,
        default_launch,
        repos,
        group,
        project_enabled,
    } = source.clone();
    if ws.kind == kind {
        ws.shell = shell;
    }
    ws.name = name;
    ws.launches = launches;
    ws.agent = agent;
    ws.worker = worker;
    ws.delivery = delivery;
    ws.use_schedule = use_schedule;
    ws.default_launch = default_launch;
    ws.repos = repos;
    ws.group = group;
    ws.project_enabled = project_enabled;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspaces::RepoConfig;

    fn workspace() -> Workspace {
        let mut ws = Workspace::new("ws-1".into(), " App ".into(), TargetKind::Windows, "C:\\app".into());
        ws.launches = vec![Launch { id: "ln-1".into(), name: "Dev".into(), command: " npm run dev ".into() }];
        ws
    }

    #[test]
    fn values_are_normalized_like_the_ones_set_by_hand() {
        let mut ws = workspace();
        ws.distro = Some("Ubuntu".into());
        ws.group = Some("  Clienti   Aleide ".into());
        let checked = checked_workspace(ws).unwrap();
        assert!(checked.notices.is_empty());
        let ws = checked.workspace;
        assert_eq!((ws.name.as_str(), ws.group.as_deref(), ws.distro), ("App", Some("Clienti Aleide"), None));
        assert_eq!(ws.launches[0].command, "npm run dev");
    }

    #[test]
    fn values_refused_by_hand_make_the_file_unacceptable() {
        let broken: [fn(&mut Workspace); 7] = [
            |ws| ws.id = "../x".into(),
            |ws| ws.name = " ".into(),
            |ws| ws.shell = Some("a\nb".into()),
            |ws| ws.kind = TargetKind::Wsl,
            |ws| ws.launches.push(ws.launches[0].clone()),
            |ws| ws.worker.rules = "x".repeat(5000),
            |ws| ws.repos = [("../fuori".to_string(), RepoConfig::default())].into(),
        ];
        for (index, change) in broken.into_iter().enumerate() {
            let mut ws = workspace();
            change(&mut ws);
            assert!(checked_workspace(ws).is_err(), "caso {index}");
        }
    }

    #[test]
    fn an_unknown_agent_is_dropped_and_reported() {
        let mut ws = workspace();
        ws.agent = Some("gone".into());
        ws.worker.agents.insert("gone".into(), Default::default());
        let checked = checked_workspace(ws).unwrap();
        assert_eq!(checked.notices.len(), 2);
        assert!(checked.workspace.agent.is_none() && checked.workspace.worker.agents.is_empty());
    }

    #[test]
    fn an_update_keeps_what_ties_the_workspace_to_this_pc() {
        let mut here = Workspace::new("ws-here".into(), "Vecchio".into(), TargetKind::Wsl, "/home/u/app".into());
        here.shell = Some("zsh".into());
        here.archived = true;
        let mut source = workspace();
        source.shell = Some("pwsh".into());
        copy_settings(&mut here, &source);
        assert_eq!((here.id.as_str(), here.path.as_str(), here.archived), ("ws-here", "/home/u/app", true));
        assert_eq!((here.shell.as_deref(), here.launches.len()), (Some("zsh"), 1));
    }
}
