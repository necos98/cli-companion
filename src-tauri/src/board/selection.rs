//! Accettazione parziale di una proposta: quali task entrano in coda e la
//! verifica che la scelta non spezzi le dipendenze interne alla proposta.

use super::TaskSpec;
use crate::validate::{ErrorCode, ValidationError};
use std::collections::HashSet;

/// I task di `specs` scelti da `ids`, nell'ordine della proposta. Ogni id deve
/// appartenere alla proposta, almeno uno; un task scelto non puo' dipendere da
/// uno della stessa proposta lasciato fuori (le dipendenze verso task gia' in
/// coda non sono toccate qui).
pub fn select_specs(specs: &[TaskSpec], ids: &[String]) -> Result<Vec<TaskSpec>, ValidationError> {
    let chosen: HashSet<&str> = ids.iter().map(String::as_str).collect();
    if chosen.is_empty() {
        return Err(ValidationError::new(ErrorCode::ProposalSelectionEmpty));
    }
    let in_proposal: HashSet<&str> = specs.iter().map(|s| s.id.as_str()).collect();
    if let Some(unknown) = ids.iter().find(|id| !in_proposal.contains(id.as_str())) {
        return Err(ValidationError::new(ErrorCode::ProposalTaskUnknown).value(unknown.as_str()));
    }
    let selected: Vec<TaskSpec> = specs.iter().filter(|s| chosen.contains(s.id.as_str())).cloned().collect();
    for spec in &selected {
        if let Some(missing) =
            spec.depends_on.iter().find(|d| in_proposal.contains(d.as_str()) && !chosen.contains(d.as_str()))
        {
            return Err(
                ValidationError::new(ErrorCode::ProposalDependencyExcluded).value(format!("{} -> {missing}", spec.id))
            );
        }
    }
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(id: &str, deps: &[&str]) -> TaskSpec {
        TaskSpec {
            id: id.into(),
            title: id.into(),
            task: "x".into(),
            depends_on: deps.iter().map(|d| d.to_string()).collect(),
            ..Default::default()
        }
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn proposal() -> Vec<TaskSpec> {
        vec![spec("a", &[]), spec("b", &["a"]), spec("c", &["queued"])]
    }

    #[test]
    fn keeps_the_order_of_the_proposal_and_drops_duplicates() {
        let picked = select_specs(&proposal(), &ids(&["c", "a", "c"])).unwrap();
        assert_eq!(picked.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    }

    #[test]
    fn dependencies_on_tasks_outside_the_proposal_are_not_checked() {
        assert!(select_specs(&proposal(), &ids(&["c"])).is_ok());
    }

    #[test]
    fn refuses_an_empty_selection() {
        let e = select_specs(&proposal(), &[]).unwrap_err();
        assert_eq!(e.code(), ErrorCode::ProposalSelectionEmpty);
    }

    #[test]
    fn refuses_an_id_outside_the_proposal() {
        let e = select_specs(&proposal(), &ids(&["a", "zzz"])).unwrap_err();
        assert_eq!(e.code(), ErrorCode::ProposalTaskUnknown);
        assert!(e.message_it().contains("zzz"));
    }

    #[test]
    fn refuses_a_task_whose_dependency_in_the_proposal_is_left_out() {
        let e = select_specs(&proposal(), &ids(&["b"])).unwrap_err();
        assert_eq!(e.code(), ErrorCode::ProposalDependencyExcluded);
        assert!(e.message_it().contains("b -> a"), "{}", e.message_it());
        assert!(e.message_en().contains("b -> a"));
    }
}
