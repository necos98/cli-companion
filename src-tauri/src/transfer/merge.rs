//! La configurazione che risulta dall'import: pura, non scrive nulla.

use super::config::{AppState, Config, CustomSounds};
use super::pending::PendingWorkspace;
use super::places::{remap, Host, Place, RootMapping};
use super::plan::{is_same_origin, Action, Outcome, PlannedWorkspace};
use crate::bots::{bot_launch_id, merge_bots, BOT_LAUNCH_PREFIX};
use crate::headroom::HeadroomSettings;
use crate::platform::TargetKind;
use crate::telegram::TelegramAlerts;
use crate::user_skills::SkillInput;
use crate::workspaces::{copy_settings, unify_group_names, SavedFolders, Workspace};
use std::collections::{BTreeMap, HashSet};

/// Cio' che si importa e come.
pub(super) struct Incoming<'a> {
    pub config: &'a Config,
    pub plan: &'a [PlannedWorkspace],
    /// Radici cambiate, gia' controllate (`plan::checked_mappings`).
    pub mappings: &'a [RootMapping],
    /// Valgono le impostazioni generali del file; altrimenti quelle gia' cambiate qui restano e si
    /// aggiunge cio' che manca.
    pub replace: bool,
    pub host: &'a Host,
}

/// Cio' che questo PC ha fuori dagli store dei file di configurazione.
pub(super) struct LocalExtras {
    pub skills: HashSet<String>,
    pub telegram_alerts: TelegramAlerts,
}

/// Come e' andata, per workspace.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Counts {
    pub added: usize,
    pub updated: usize,
    pub kept: usize,
    pub skipped: usize,
}

/// Il risultato di un import, da scrivere tutto insieme.
#[derive(Debug)]
pub(super) struct Merged {
    pub next: AppState,
    pub skills: Vec<SkillInput>,
    /// I suoni personalizzati che sostituiscono quelli di qui; `None`: restano questi.
    pub sounds: Option<CustomSounds>,
    pub telegram_alerts: Option<TelegramAlerts>,
    pub counts: Counts,
    /// I workspace appena finiti fra quelli da completare: id qui e id nell'export.
    pub pending: Vec<(String, String)>,
    pub notices: Vec<String>,
}

/// Applica `incoming` a `current`. I workspace seguono le scelte del piano.
pub(super) fn merge(
    current: &AppState,
    local: &LocalExtras,
    incoming: &Incoming,
    new_id: &mut dyn FnMut() -> String,
) -> Result<Merged, String> {
    let Incoming { config, replace, host, .. } = *incoming;
    let mut next = current.clone();
    let mut notices = Vec::new();
    let mut bot_ids = BTreeMap::new();

    choose(&mut next.workspace_defaults, config.workspace_defaults.as_ref(), replace);
    choose(&mut next.integrations, config.integrations.as_ref(), replace);
    choose(&mut next.schedule, config.schedule.as_ref(), replace);
    choose(&mut next.dictation, config.dictation.as_ref(), replace);
    choose(&mut next.voice, config.voice.as_ref(), replace);
    let launches_imported = choose(&mut next.launch_settings, config.launch_settings.as_ref(), replace);
    let sounds_imported = choose(&mut next.notify_sounds, config.notify_sounds.as_ref(), replace);
    if let Some(headroom) = &config.headroom {
        // L'eseguibile e' un percorso di questo PC.
        let executable = current.headroom.executable.clone();
        choose(&mut next.headroom, Some(&HeadroomSettings { executable, ..headroom.clone() }), replace);
        if headroom.enabled && !host.windows {
            notices.push("Headroom instrada le sessioni solo su Windows: qui non ha effetto".to_string());
        }
    }
    if let Some(bots) = &config.bots {
        let merged = merge_bots(&current.bots.agents, &bots.agents, replace)?;
        next.bots.agents = merged.agents;
        bot_ids = merged.ids;
    }
    if let Some(folders) = &config.search_folders {
        merge_search_folders(&mut next.search_folders, folders, incoming, &mut notices);
    }
    if launches_imported {
        map_bot_launch(&mut next.launch_settings.default_launch, &bot_ids);
    }
    let (counts, pending) = merge_workspaces(&mut next, incoming, &bot_ids, new_id)?;
    drop_missing_bots(&mut next, &mut notices);

    let wanted = |skill: &&SkillInput| replace || !local.skills.contains(&skill.name);
    let alerts = config.telegram_alerts.filter(|_| replace || local.telegram_alerts == TelegramAlerts::default());
    Ok(Merged {
        next,
        skills: config.skills.iter().filter(wanted).cloned().collect(),
        sounds: sounds_imported.then(|| config.sounds.clone()),
        telegram_alerts: alerts.filter(|alerts| *alerts != local.telegram_alerts),
        counts,
        pending,
        notices,
    })
}

/// Un'impostazione unica: vale quella del file se si sostituisce o se qui e' ancora quella di fabbrica.
fn choose<T: Clone + PartialEq + Default>(current: &mut T, incoming: Option<&T>, replace: bool) -> bool {
    let Some(incoming) = incoming else { return false };
    let take = replace || *current == T::default();
    if take {
        *current = incoming.clone();
    }
    take
}

fn merge_search_folders(
    current: &mut SavedFolders,
    folders: &SavedFolders,
    incoming: &Incoming,
    notices: &mut Vec<String>,
) {
    if incoming.replace {
        *current = SavedFolders::default();
    }
    let mut usable = Vec::new();
    for folder in folders.chosen() {
        let place = remap(&Place::local(folder.clone()), incoming.mappings);
        if place.distro.is_none() && incoming.host.refusal(&place).is_none() {
            usable.push(place.path);
        } else {
            notices.push(format!("Cartella di ricerca non importata: {folder}"));
        }
    }
    let refused = current.extend_with(&usable);
    notices.extend(refused.into_iter().map(|why| format!("Cartella di ricerca non importata: {why}")));
}

/// Anche i workspace in attesa, con l'id che hanno qui e quello dell'export.
type WorkspaceResult = (Counts, Vec<(String, String)>);

fn merge_workspaces(
    next: &mut AppState,
    incoming: &Incoming,
    bot_ids: &BTreeMap<String, String>,
    new_id: &mut dyn FnMut() -> String,
) -> Result<WorkspaceResult, String> {
    let mut counts = Counts::default();
    let mut pending = Vec::new();
    for (ws, planned) in incoming.config.workspaces.iter().zip(incoming.plan) {
        let mut ws = ws.clone();
        map_bot_launch(&mut ws.default_launch, bot_ids);
        planned.place.clone().apply_to(&mut ws);
        if planned.action == Action::Skip {
            counts.skipped += 1;
            continue;
        }
        // Una reimportazione ritrova quelli gia' in attesa: si decidono di nuovo, senza doppioni.
        let key = planned.place.key();
        next.pending.retain(|p| !is_same_origin(&p.workspace, &ws) && Place::of(&p.workspace).key() != key);
        if let Some(id) = &planned.existing_id {
            if planned.action == Action::Update {
                let here = next.workspaces.iter_mut().find(|w| w.id == *id);
                copy_settings(here.ok_or("un workspace da aggiornare non c'è più")?, &ws);
                counts.updated += 1;
            } else {
                counts.kept += 1;
            }
            continue;
        }
        let exported_id = ws.id.clone();
        while is_used(next, &ws.id) {
            ws.id = new_id();
        }
        if planned.outcome == Outcome::Found {
            counts.added += 1;
            next.workspaces.push(ws);
        } else {
            pending.push((ws.id.clone(), exported_id));
            let (repositories, manual) = (planned.repositories.clone(), planned.manual.clone());
            next.pending.push(PendingWorkspace { workspace: ws, repositories, manual });
        }
    }
    unify_group_names(&mut next.workspaces);
    Ok((counts, pending))
}

fn is_used(state: &AppState, id: &str) -> bool {
    state.workspaces.iter().chain(state.pending.iter().map(|p| &p.workspace)).any(|w| w.id == id)
}

/// Un Bot importato puo' avere qui un altro id.
fn map_bot_launch(launch: &mut Option<String>, ids: &BTreeMap<String, String>) {
    let bot = launch.as_deref().and_then(|id| id.strip_prefix(BOT_LAUNCH_PREFIX));
    if let Some(id) = bot.and_then(|bot| ids.get(bot)) {
        *launch = Some(bot_launch_id(id));
    }
}

/// Un avvio predefinito che apre un Bot che qui non c'e' torna a ereditare.
fn drop_missing_bots(next: &mut AppState, notices: &mut Vec<String>) {
    let bots: HashSet<String> = next.bots.agents.iter().map(|b| bot_launch_id(&b.id)).collect();
    let missing = |launch: &Option<String>| {
        launch.as_ref().is_some_and(|id| id.starts_with(BOT_LAUNCH_PREFIX) && !bots.contains(id))
    };
    if missing(&next.launch_settings.default_launch) {
        next.launch_settings.default_launch = None;
        notices.push("L'avvio predefinito apriva un ruolo che non c'è: torna la shell".to_string());
    }
    let waiting = next.pending.iter_mut().map(|p| &mut p.workspace);
    for ws in next.workspaces.iter_mut().chain(waiting) {
        if missing(&ws.default_launch) {
            ws.default_launch = None;
            notices.push(format!("{}: l'avvio predefinito apriva un ruolo che non c'è", ws.name));
        }
    }
}

/// Adatta la configurazione a un altro sistema operativo: cio' che non vale qui si toglie e lo si dice.
pub(super) fn adapt_to_host(config: &mut Config, from_windows: bool, host: &Host, notices: &mut Vec<String>) {
    if from_windows == host.windows {
        return;
    }
    notices
        .push("L'export arriva da un altro sistema operativo: controlla avvii e comandi di preparazione".to_string());
    for ws in &mut config.workspaces {
        adapt_workspace(ws, host, notices);
    }
}

fn adapt_workspace(ws: &mut Workspace, host: &Host, notices: &mut Vec<String>) {
    if let (Some(distro), false) = (&ws.distro, host.windows) {
        notices.push(format!("{}: era nella distro WSL “{distro}”, qui diventa una cartella locale", ws.name));
        // La shell di una distro Linux vale anche qui: si cambia solo l'ambiente.
        ws.kind = TargetKind::Windows;
        ws.distro = None;
    } else if let Some(shell) = ws.shell.take() {
        notices.push(format!("{}: la shell “{shell}” non vale qui, si usa quella predefinita", ws.name));
    }
}
