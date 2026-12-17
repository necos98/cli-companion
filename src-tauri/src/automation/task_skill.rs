//! La skill del Bot di un task: come la carica l'agente del worker e cosa ne
//! legge il worker in `get_task`. L'esistenza di una skill utente la verifica
//! l'avvio (vedi `worktrees::start`), perche' serve il disco.

use crate::agents::{presets::PRESETS, registry, worker_skill_invocation, LaunchSkill};
use crate::board::{texts, Task};
use serde_json::Value;

/// Il nome con cui l'agente del task carica la sua skill; `None` se il task non
/// ne ha una o se l'agente non sa caricarla.
pub(super) fn invocation(task: &Task) -> Option<String> {
    let skill = task.skill.as_ref()?;
    worker_skill_invocation(registry::find(&task.agent).ok()?, skill.launch_skill())
}

fn plugin_skill_file(task: &Task) -> Option<String> {
    let LaunchSkill::Plugin(id) = task.skill.as_ref()?.launch_skill() else {
        return None;
    };
    let preset = PRESETS.iter().find(|p| p.id == id)?;
    registry::find(&task.agent).ok()?.capabilities().plugin_skills?.worker_skill_file(preset)
}

/// Aggiunge a una risposta di `get_task` il campo `skill` e, in testa alle
/// istruzioni, la riga che chiede di caricarla. Senza skill non cambia nulla.
pub(super) fn add_to_task_json(out: &mut Value, task: &Task) {
    let Some(invocation) = invocation(task) else {
        return;
    };
    if let Some(instructions) = out["instructions"].as_str() {
        let line = texts::skill_instruction(&invocation, plugin_skill_file(task).as_deref());
        out["instructions"] = format!("{line}\n\n{instructions}").into();
    }
    out["skill"] = invocation.into();
}
