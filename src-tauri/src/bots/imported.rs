//! Bot letti dall'export di un altro PC: validazione (il file non e' fidato) e unione con quelli
//! di questo. Puro.

use super::agent::{AgentBot, AgentBotDraft, ModelChoice, SkillRef};
use super::agent_bots::{new_id, AGENT_BOTS_MAX};
use super::catalog::AgentCatalog;
use super::presets::{self, ensure_general, USER_ID_PREFIX};
use super::validate::validate_draft;
use crate::agents::presets::PRESETS as PLUGIN_SKILLS;
use crate::agents::registry;
use crate::validate::{clip, valid_workspace_id};
use std::collections::{BTreeMap, HashSet};

/// Lunghezza massima dell'id di un Bot importato.
const MAX_ID_LEN: usize = 80;

/// I Bot con ogni campo validato come quando li si scrive a mano, e cio' che di loro non vale in
/// questa versione. Un agente soltanto disattivato va bene: lo si puo' riaccendere.
pub(crate) fn checked_bots(bots: Vec<AgentBot>) -> Result<(Vec<AgentBot>, Vec<String>), String> {
    if bots.len() > AGENT_BOTS_MAX + presets::PRESETS.len() {
        return Err(format!("al massimo {AGENT_BOTS_MAX} ruoli"));
    }
    let registered = registry::all();
    let catalog = AgentCatalog::new(registered, registered.iter().map(|i| i.id().to_string()).collect());
    let mut notices = Vec::new();
    let mut seen = HashSet::new();
    let mut checked = Vec::with_capacity(bots.len());
    for bot in bots {
        let label = clip(&bot.name);
        let bot = check(bot, &catalog, &mut notices).map_err(|e| format!("ruolo “{label}”: {e}"))?;
        if !seen.insert(format!("id:{}", bot.id)) || !seen.insert(format!("name:{}", bot.name.to_lowercase())) {
            return Err(format!("ruolo “{label}”: id o nome ripetuto"));
        }
        checked.push(bot);
    }
    ensure_general(&mut checked);
    Ok((checked, notices))
}

fn check(mut bot: AgentBot, catalog: &AgentCatalog, notices: &mut Vec<String>) -> Result<AgentBot, String> {
    if !valid_workspace_id(&bot.id) || bot.id.len() > MAX_ID_LEN {
        return Err("id non valido".to_string());
    }
    if let Some(agent) = bot.agent.take_if(|id| registry::find(id).is_err()) {
        notices.push(format!("{}: l'agente “{}” non c'è in questa versione", clip(&bot.name), clip(&agent)));
        bot.effort = None;
        if matches!(bot.model, ModelChoice::Id(_)) {
            bot.model = ModelChoice::Default;
        }
    }
    let unknown_skill = |skill: &mut SkillRef| match skill {
        SkillRef::Plugin(id) => !PLUGIN_SKILLS.iter().any(|p| p.id == id),
        SkillRef::User(_) => false,
    };
    if let Some(skill) = bot.skill.take_if(unknown_skill) {
        notices.push(format!("{}: la skill “{}” non c'è in questa versione", clip(&bot.name), clip(skill.id())));
    }
    let preset = bot.preset.filter(|id| presets::find(id).is_some());
    let draft = AgentBotDraft {
        name: bot.name,
        task: bot.task,
        agent: bot.agent,
        model: bot.model,
        effort: bot.effort,
        skill: bot.skill,
        kinds: bot.kinds,
        enabled: bot.enabled,
    };
    Ok(with_fields(bot.id, preset, validate_draft(draft, catalog)?))
}

fn with_fields(id: String, preset: Option<String>, draft: AgentBotDraft) -> AgentBot {
    let AgentBotDraft { name, task, agent, model, effort, skill, kinds, enabled } = draft;
    AgentBot { id, name, task, agent, model, effort, skill, kinds, enabled, preset }
}

/// I Bot dopo l'unione e, per ogni Bot importato, l'id che ha qui.
#[derive(Debug)]
pub(crate) struct MergedBots {
    pub agents: Vec<AgentBot>,
    pub ids: BTreeMap<String, String>,
}

/// Un Bot dell'utente e' lo stesso se ha lo stesso nome; i predefiniti e i loro derivati, che hanno un
/// id fisso, se hanno lo stesso id. `replace`: valgono quelli importati, e di questo PC restano solo i
/// Bot dell'utente che il file non ha; altrimenti restano tutti quelli di questo PC e si aggiungono gli altri.
pub(crate) fn merge_bots(local: &[AgentBot], incoming: &[AgentBot], replace: bool) -> Result<MergedBots, String> {
    let twin = |bot: &AgentBot| local.iter().find(|here| is_same(here, bot));
    let mut ids = BTreeMap::new();
    let mut agents: Vec<AgentBot> = if replace { Vec::new() } else { local.to_vec() };
    for bot in incoming {
        let here = twin(bot);
        let taken = |id: &str| local.iter().chain(&agents).any(|b| b.id == id);
        let id = match here {
            Some(here) => here.id.clone(),
            None if taken(&bot.id) => new_id(&[local, &agents].concat(), &bot.name),
            None => bot.id.clone(),
        };
        ids.insert(bot.id.clone(), id.clone());
        if replace || here.is_none() {
            agents.push(AgentBot { id, ..bot.clone() });
        }
    }
    if replace {
        let kept = local.iter().filter(|b| is_custom(b) && !incoming.iter().any(|bot| is_same(b, bot)));
        agents.extend(kept.cloned());
    }
    make_names_unique(&mut agents);
    ensure_general(&mut agents);
    if agents.iter().filter(|b| is_custom(b)).count() > AGENT_BOTS_MAX {
        return Err(format!("con i ruoli importati se ne supererebbero {AGENT_BOTS_MAX}: eliminane qualcuno"));
    }
    Ok(MergedBots { agents, ids })
}

fn is_custom(bot: &AgentBot) -> bool {
    bot.id.starts_with(USER_ID_PREFIX)
}

fn is_same(here: &AgentBot, bot: &AgentBot) -> bool {
    match (is_custom(here), is_custom(bot)) {
        (true, true) => here.name.to_lowercase() == bot.name.to_lowercase(),
        (false, false) => here.id == bot.id,
        _ => false,
    }
}

/// Un predefinito rinominato in un PC puo' avere il nome di un Bot dell'altro: il secondo prende un numero.
fn make_names_unique(agents: &mut [AgentBot]) {
    for index in 1..agents.len() {
        let (before, rest) = agents.split_at_mut(index);
        rest[0].name = super::agent_bots::free_name(before, &rest[0].name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots::default_agent_bots;

    fn custom(id: &str, name: &str) -> AgentBot {
        let preset = default_agent_bots().remove(0);
        AgentBot { id: id.into(), name: name.into(), preset: None, ..preset }
    }

    fn with(bots: &[AgentBot]) -> Vec<AgentBot> {
        [default_agent_bots(), bots.to_vec()].concat()
    }

    fn ids(bots: &[AgentBot]) -> Vec<&str> {
        bots.iter().map(|b| b.id.as_str()).collect()
    }

    #[test]
    fn the_saved_bots_are_valid_and_come_back_equal() {
        let bots = with(&[custom("custom-x", "X")]);
        let (checked, notices) = checked_bots(bots.clone()).unwrap();
        assert_eq!((checked, notices.len()), (bots, 0));
    }

    #[test]
    fn what_this_version_does_not_know_is_dropped_and_reported() {
        let mut bot = custom("custom-x", "X");
        bot.agent = Some("gone".into());
        bot.model = ModelChoice::Id("gone-1".into());
        bot.skill = Some(SkillRef::Plugin("gone".into()));
        let (checked, notices) = checked_bots(with(&[bot])).unwrap();
        let bot = checked.last().unwrap();
        assert_eq!((bot.agent.as_deref(), &bot.model, &bot.skill), (None, &ModelChoice::Default, &None));
        assert_eq!(notices.len(), 2);
    }

    #[test]
    fn invalid_or_repeated_bots_are_refused() {
        for bad in [custom("../x", "X"), custom("custom-x", ""), custom("general", "X")] {
            assert!(checked_bots(with(&[bad])).is_err());
        }
        assert!(checked_bots(with(&[custom("custom-a", "Uno"), custom("custom-b", "UNO")])).is_err());
    }

    #[test]
    fn replacing_reproduces_the_imported_bots_and_keeps_the_ones_created_here() {
        let mut incoming = with(&[custom("custom-x", "X")]);
        incoming.remove(3);
        assert_eq!(merge_bots(&default_agent_bots(), &incoming, true).unwrap().agents, incoming);
        let mine = custom("custom-mine", "Mio");
        let merged = merge_bots(&with(std::slice::from_ref(&mine)), &incoming, true).unwrap();
        assert_eq!(merged.agents.last(), Some(&mine));
    }

    #[test]
    fn merging_keeps_what_is_here_and_adds_the_rest_once() {
        let mut here = default_agent_bots();
        here[0].task = "scritto qui".into();
        let incoming = with(&[custom("custom-x", "X")]);
        let first = merge_bots(&here, &incoming, false).unwrap();
        assert_eq!(first.agents[0].task, "scritto qui");
        assert_eq!(ids(&first.agents).last(), Some(&"custom-x"));
        assert_eq!(merge_bots(&first.agents, &incoming, false).unwrap().agents, first.agents);
    }

    #[test]
    fn an_id_already_used_by_another_bot_is_regenerated_and_mapped() {
        let here = with(&[custom("custom-x", "Altro")]);
        for replace in [false, true] {
            let merged = merge_bots(&here, &with(&[custom("custom-x", "X")]), replace).unwrap();
            let id = &merged.ids["custom-x"];
            assert_ne!(id, "custom-x");
            assert!(merged.agents.iter().any(|b| b.id == *id && b.name == "X"));
            assert!(merged.agents.iter().any(|b| b.id == "custom-x" && b.name == "Altro"));
        }
    }
}
