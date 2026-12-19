//! Spostarsi nell'app: si risolve il nome e poi ci va l'interfaccia, che dice se ci e'
//! riuscita.

use super::lookup::{self, Care};
use super::{Outcome, Params, Step};
use crate::assistant::port::AssistantPort;
use crate::assistant::ui::{AssistantPlace, AssistantSection, AssistantSettingsPage, AssistantUiAction};

#[derive(Clone, Copy)]
enum Page {
    Home,
    Waiting,
    Terminals,
    Workspace,
    Session,
    Task,
    Settings,
}

#[derive(Clone, Copy)]
enum SettingsPage {
    App,
    Agents,
    Roles,
    Workspace,
}

/// Dove vuole andare il modello, coi nomi ancora da risolvere.
pub struct Destination<'a> {
    page: Page,
    section: Option<AssistantSection>,
    settings: SettingsPage,
    workspace: Option<&'a str>,
    session: Option<&'a str>,
    task: Option<&'a str>,
}

impl<'a> Destination<'a> {
    pub fn parse(params: &Params<'a>) -> Result<Self, String> {
        let page = match params.word("page")? {
            Some("home") => Page::Home,
            Some("waiting") => Page::Waiting,
            Some("terminals") => Page::Terminals,
            Some("workspace") => Page::Workspace,
            Some("session") => Page::Session,
            Some("task") => Page::Task,
            Some("settings") => Page::Settings,
            _ => return Err("unknown page".to_string()),
        };
        let section = match params.word("section")? {
            None => None,
            Some("sessions") => Some(AssistantSection::Sessions),
            Some("tasks") => Some(AssistantSection::Tasks),
            Some("code") => Some(AssistantSection::Code),
            Some(_) => return Err("unknown section".to_string()),
        };
        let settings = match params.word("settings")? {
            None | Some("app") => SettingsPage::App,
            Some("agents") => SettingsPage::Agents,
            Some("roles") => SettingsPage::Roles,
            Some("workspace") => SettingsPage::Workspace,
            Some(_) => return Err("unknown settings page".to_string()),
        };
        let (workspace, session, task) = (params.name("workspace")?, params.name("session")?, params.name("task")?);
        Ok(Self { page, section, settings, workspace, session, task })
    }
}

pub fn go_to(app: &dyn AssistantPort, to: &Destination) -> Step<Outcome> {
    let (place, about) = place(app, to)?;
    match app.ask_ui(AssistantUiAction::Go { place }) {
        Ok(_) => Ok(Outcome::done(about)),
        Err(told) => Err(Outcome::failed("the app did not open that page", told)),
    }
}

/// Dove andare davvero, e come dirlo all'utente.
fn place(app: &dyn AssistantPort, to: &Destination) -> Step<(AssistantPlace, String)> {
    let workspace = || lookup::workspace(app, to.workspace, Care::Enough).map(|b| (b.view.workspace_id, b.name));
    Ok(match to.page {
        Page::Home => (AssistantPlace::Home, "Home".to_string()),
        Page::Waiting if to.workspace.is_none() => {
            (AssistantPlace::Waiting { workspace_id: None }, "In attesa di te".to_string())
        }
        Page::Waiting => {
            let (id, name) = workspace()?;
            (AssistantPlace::Waiting { workspace_id: Some(id) }, lookup::place("In attesa di te", &name))
        }
        Page::Terminals => (AssistantPlace::Terminals, "Terminali".to_string()),
        Page::Workspace => {
            let (workspace_id, name) = workspace()?;
            (AssistantPlace::Workspace { workspace_id, section: to.section }, lookup::title(&name))
        }
        Page::Session => {
            let found = lookup::session(app, to.workspace, to.session, Care::Enough)?;
            let about = lookup::place(&found.workspace, &found.session.title);
            (AssistantPlace::Session { tab_id: found.session.tab_id }, about)
        }
        Page::Task => {
            let tasks = lookup::tasks(&lookup::workspaces(app, to.workspace)?);
            let none = "Non trovo quel task.";
            let found = match to.task {
                Some(asked) => lookup::pick(asked, &tasks, Care::Enough, none)?,
                None => lookup::only(&tasks, none)?,
            };
            let about = lookup::place(&found.workspace, &found.task.task.title);
            (AssistantPlace::Task { workspace_id: found.workspace_id, task_id: found.task.task.id }, about)
        }
        Page::Settings => {
            let (page, name) = match to.settings {
                SettingsPage::App => (AssistantSettingsPage::App, "Generale".to_string()),
                SettingsPage::Agents => (AssistantSettingsPage::Agents, "Agenti".to_string()),
                SettingsPage::Roles => (AssistantSettingsPage::Roles, "Ruoli".to_string()),
                SettingsPage::Workspace => {
                    let (workspace_id, name) = workspace()?;
                    (AssistantSettingsPage::Workspace { workspace_id }, name)
                }
            };
            (AssistantPlace::Settings { page }, lookup::place("Impostazioni", &name))
        }
    })
}
