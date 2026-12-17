//! Operazioni sugli obiettivi. Entrare in una milestone congelata o uscirne
//! cambia il suo perimetro: e' una ripianificazione.

use super::super::fields::{self, TEXT_MAX};
use super::super::history::Events;
use super::super::links::TaskLinks;
use super::super::model::{GoalState, Project, ProjectEntity, ProjectEventKind, ProjectGoal, ProjectRef};
use super::super::ops::{GoalPatch, Replan};
use super::{duplicate, limit_reached, replan, GOALS_MAX};
use crate::validate::{ErrorCode, ValidationError};

pub(super) struct NewGoal<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    pub milestone: &'a Option<String>,
}

pub(super) fn create(
    p: &mut Project,
    ev: &mut Events,
    new: NewGoal,
    replan_with: Option<&Replan>,
) -> Result<(), ValidationError> {
    fields::check_id(new.id)?;
    if p.goals.iter().any(|g| g.id == new.id) {
        return Err(duplicate(new.id));
    }
    if p.goals.len() >= GOALS_MAX {
        return Err(limit_reached("goals", GOALS_MAX));
    }
    let goal = ProjectGoal {
        id: new.id.to_string(),
        title: fields::title(new.title)?,
        description: fields::optional("description", new.description, TEXT_MAX)?,
        milestone: new.milestone.clone(),
        state: GoalState::Open,
        completions: Vec::new(),
        unsuccessful_tasks: Vec::new(),
    };
    if let Some(milestone) = &goal.milestone {
        p.milestone_position(milestone)?;
    }
    let touched: Vec<&str> = goal.milestone.as_deref().into_iter().collect();
    replan::check(p, ev, &touched, replan_with, ProjectRef::new(ProjectEntity::Goal, &goal.id))?;
    ev.on(ProjectEventKind::GoalCreated, ProjectEntity::Goal, &goal.id, &goal.title);
    p.goals.push(goal);
    Ok(())
}

pub(super) fn update(
    p: &mut Project,
    ev: &mut Events,
    id: &str,
    set: &GoalPatch,
    replan_with: Option<&Replan>,
) -> Result<(), ValidationError> {
    let index = p.goal_position(id)?;
    if *set == GoalPatch::default() {
        return Err(ValidationError::new(ErrorCode::ProjectPatchEmpty));
    }
    let title = set.title.as_deref().map(fields::title).transpose()?;
    let description = set.description.as_deref().map(|d| fields::optional("description", d, TEXT_MAX)).transpose()?;
    if let Some(Some(milestone)) = &set.milestone {
        p.milestone_position(milestone)?;
    }
    let current = &p.goals[index].milestone;
    let moved = set.milestone.as_ref().filter(|m| *m != current);
    let touched: Vec<&str> = match moved {
        Some(to) => current.as_deref().into_iter().chain(to.as_deref()).collect(),
        None => Vec::new(),
    };
    replan::check(p, ev, &touched, replan_with, ProjectRef::new(ProjectEntity::Goal, id))?;
    let goal = &mut p.goals[index];
    if let Some(title) = title {
        goal.title = title;
    }
    if let Some(description) = description {
        goal.description = description;
    }
    if let Some(milestone) = &set.milestone {
        goal.milestone = milestone.clone();
    }
    if let Some(state) = set.state {
        goal.state = state;
    }
    ev.on(ProjectEventKind::GoalUpdated, ProjectEntity::Goal, id, &goal.title);
    Ok(())
}

pub(super) fn remove(
    p: &mut Project,
    ev: &mut Events,
    links: &TaskLinks,
    id: &str,
    replan_with: Option<&Replan>,
) -> Result<(), ValidationError> {
    let index = p.goal_position(id)?;
    ensure_removable(p, links, id)?;
    let touched: Vec<&str> = p.goals[index].milestone.as_deref().into_iter().collect();
    replan::check(p, ev, &touched, replan_with, ProjectRef::new(ProjectEntity::Goal, id))?;
    let goal = p.goals.remove(index);
    ev.on(ProjectEventKind::GoalRemoved, ProjectEntity::Goal, id, &goal.title);
    Ok(())
}

/// L'unico punto che decide se un obiettivo si puo' rimuovere: no se qualcosa
/// lo riferisce (task della board collegati, task conclusi registrati,
/// elementi del backlog promossi, decisioni). In quel caso lo si porta a `dropped`.
fn ensure_removable(p: &Project, links: &TaskLinks, id: &str) -> Result<(), ValidationError> {
    let completed = p.goals.iter().any(|g| g.id == id && !g.completions.is_empty());
    let in_backlog = p.backlog.iter().any(|b| b.goal.as_deref() == Some(id));
    let in_decisions = p.decisions.iter().any(|d| d.goals.iter().any(|g| g == id));
    if links.has_tasks(id) || completed || in_backlog || in_decisions {
        return Err(ValidationError::new(ErrorCode::ProjectGoalReferenced).value(id));
    }
    Ok(())
}
