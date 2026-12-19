//! Errore di validazione tipizzato: un codice stabile, i parametri e l'eventuale
//! contesto (avvio, repository, lista di regole). Il testo non e' nel chiamante:
//! lo produce questo modulo, in italiano per l'interfaccia e in inglese per gli
//! strumenti MCP (letti dal modello). Ogni codice porta entrambe le lingue nella
//! stessa riga della tabella, quindi non puo' averne una sola.

use std::fmt;

/// Segnaposto dei modelli di messaggio.
const PLACEHOLDER_MAX: &str = "{max}";
const PLACEHOLDER_MIN: &str = "{min}";
const PLACEHOLDER_VALUE: &str = "{value}";
/// Al posto di un valore da non citare.
const HIDDEN_VALUE: &str = "…";
/// Chiave della proposta sotto cui si collocano gli errori di un agente.
const AGENT_PREFIX: &str = "worker_agents";

/// Definisce `ErrorCode`, l'elenco `ALL` e i due modelli (italiano, inglese) di
/// ciascun codice. Un codice senza i due modelli non compila.
macro_rules! error_codes {
    ($($variant:ident => ($it:literal, $en:literal),)+) => {
        /// Motivo (stabile) per cui un valore e' stato rifiutato.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum ErrorCode {
            $($variant,)+
        }

        impl ErrorCode {
            /// Tutti i codici (per i test di completezza dei messaggi).
            pub const ALL: &'static [ErrorCode] = &[$(ErrorCode::$variant,)+];

            /// Modelli `(italiano, inglese)`; i segnaposto sono `{max}`, `{min}`, `{value}`.
            fn templates(self) -> (&'static str, &'static str) {
                match self {
                    $(ErrorCode::$variant => ($it, $en),)+
                }
            }
        }
    };
}

error_codes! {
    // Workspace.
    ShellTooLong => ("shell troppo lunga (max {max} caratteri)", "shell too long (max {max} characters)"),
    ShellControlChars => (
        "la shell non puo' contenere caratteri di controllo",
        "shell cannot contain control characters"
    ),
    GroupNameMissing => ("nome del gruppo mancante", "group name is missing"),
    GroupNameTooLong => (
        "nome del gruppo troppo lungo (max {max} caratteri)",
        "group name too long (max {max} characters)"
    ),
    GroupNameControlChars => (
        "il nome del gruppo non puo' contenere caratteri di controllo",
        "group name cannot contain control characters"
    ),
    GroupExists => ("esiste gia' un gruppo \"{value}\"", "a group named \"{value}\" already exists"),
    // Impostazioni dei worker.
    RulesTooLong => ("regole troppo lunghe (max {max} caratteri)", "worker_rules too long (max {max} characters)"),
    RulesControlChars => (
        "le regole non possono contenere caratteri di controllo",
        "worker_rules cannot contain control characters"
    ),
    PermissionInvalid => (
        "permesso non valido (usa plan, default, accept-edits o bypass)",
        "invalid worker_permission (use plan, default, accept-edits or bypass)"
    ),
    ModelInvalid => (
        "modello non valido (solo lettere, cifre, '.', '_' e '-', max {max})",
        "invalid worker_model (letters, digits, '.', '_' and '-' only, max {max} characters)"
    ),
    PermissionRulesTooMany => ("troppe regole (massimo {max})", "too many rules (max {max})"),
    PermissionRuleTooLong => (
        "regola \"{value}\": piu' lunga di {max} caratteri",
        "rule \"{value}\": longer than {max} characters"
    ),
    PermissionRuleControlChars => (
        "regola \"{value}\": contiene a capo o caratteri di controllo",
        "rule \"{value}\": contains newlines or control characters"
    ),
    PermissionRuleBadShape => (
        "regola \"{value}\": forma non valida per l'agente dei worker",
        "rule \"{value}\": not a valid rule for the worker agent"
    ),
    PermissionRulesUnsupported => (
        "l'agente dei worker non supporta le regole di permesso",
        "the worker agent does not support permission rules"
    ),
    // Agente dei worker e relative impostazioni.
    AgentUnknown => ("agente sconosciuto: {value}", "unknown agent: {value}"),
    AgentDisabled => (
        "{value} e' disabilitato: abilitalo nelle impostazioni delle integrazioni",
        "{value} is disabled: enable it in the integrations settings"
    ),
    AgentWithoutAutomation => (
        "{value} non supporta le sessioni automatiche",
        "{value} does not support automated sessions"
    ),
    ModelNotForAgent => ("modello non accettato dall'agente: {value}", "model not accepted by the agent: {value}"),
    PermissionRuleTakesNoArguments => (
        "regola \"{value}\": questo tipo di regola non accetta argomenti",
        "rule \"{value}\": this kind of rule takes no arguments"
    ),
    // Configurazione di un repository.
    BaseBranchInvalid => ("branch base non valido: {value}", "invalid base_branch: {value}"),
    ContainerRootInvalid => ("percorso nel container non valido", "invalid container_root"),
    CopyPathNotRelative => (
        "il percorso da copiare deve essere relativo al repository: {value}",
        "copy_ignored paths must be relative to the repository: {value}"
    ),
    CopyPathEscapes => (
        "percorso da copiare non valido (niente '..' ne' la radice): {value}",
        "invalid copy_ignored path (no '..', not the repository root): {value}"
    ),
    CopyPathInvalid => (
        "percorso da copiare non valido: {value}",
        "invalid copy_ignored path (no control characters, max {max} characters): {value}"
    ),
    CopyPathsTooMany => ("troppi percorsi da copiare (max {max})", "too many copy_ignored paths (max {max})"),
    SetupCommandMultiline => (
        "il comando di setup deve stare su una riga: {value}",
        "setup commands must be single-line: {value}"
    ),
    CleanupCommandMultiline => (
        "il comando di pulizia deve stare su una riga: {value}",
        "cleanup commands must be single-line: {value}"
    ),
    SetupCommandTooLong => (
        "comando di setup troppo lungo (max {max} caratteri)",
        "setup command too long (max {max} characters)"
    ),
    CleanupCommandTooLong => (
        "comando di pulizia troppo lungo (max {max} caratteri)",
        "cleanup command too long (max {max} characters)"
    ),
    SetupCommandsTooMany => ("troppi comandi di setup (max {max})", "too many setup commands (max {max})"),
    CleanupCommandsTooMany => ("troppi comandi di pulizia (max {max})", "too many cleanup commands (max {max})"),
    RepoInvalid => ("repository non valido: {value}", "{value}"),
    // Test E2E di un repository.
    E2eCommandMissing => ("comando E2E mancante", "e2e command is missing"),
    E2eCommandMultiline => ("il comando E2E deve stare su una riga", "e2e command must be single-line"),
    E2eCommandTooLong => (
        "comando E2E troppo lungo (max {max} caratteri)",
        "e2e command too long (max {max} characters)"
    ),
    E2eTimeoutInvalid => (
        "timeout E2E non valido (da {min} a {max} minuti)",
        "invalid e2e timeout_min (from {min} to {max} minutes)"
    ),
    E2eJunitMissing => ("percorso JUnit E2E mancante", "e2e junit path is missing"),
    E2eJunitNotRelative => (
        "il percorso JUnit E2E deve essere relativo al repository",
        "e2e junit path must be relative to the repository"
    ),
    E2eJunitEscapes => ("percorso JUnit E2E non valido (niente '..')", "invalid e2e junit path (no '..')"),
    E2eJunitInvalid => (
        "percorso JUnit E2E non valido (max {max} caratteri)",
        "invalid e2e junit path (no control characters, max {max} characters)"
    ),
    // Avvii personalizzati.
    LaunchNameMissing => ("nome avvio mancante", "launch name is missing"),
    LaunchNameTooLong => ("nome avvio troppo lungo (max {max} caratteri)", "launch name too long (max {max} characters)"),
    LaunchCommandMissing => ("comando avvio mancante", "launch command is missing"),
    LaunchNotFound => ("avvio non trovato", "launch not found"),
    LaunchIdUnknown => (
        "avvio non trovato: {value}",
        "launch not found: an id must be one of the workspace's current launches: {value}"
    ),
    DefaultLaunchInvalid => (
        "avvio predefinito non valido",
        "invalid default_launch (use \"shell\", the id of a workspace launch, a builtin launch id or a Bot launch id)"
    ),
    // Proposte di impostazioni.
    AgentsTooMany => (
        "troppi agenti nella proposta (max {max})",
        "too many agents in worker_agents (max {max})"
    ),
    DeliveryEmpty => ("delivery: nessun campo da modificare", "delivery: has no fields"),
    LaunchesTooMany => (
        "troppi avvii nella proposta (max {max})",
        "too many launches in the proposal (max {max})"
    ),
    LaunchIdDuplicate => ("id avvio duplicato: {value}", "duplicate launch id: {value}"),
    ReposTooMany => ("troppi repository nella proposta (max {max})", "too many repos in the proposal (max {max})"),
    RepoKeyDuplicate => ("repository duplicato nella proposta", "duplicate repo key"),
    RepoPatchEmpty => ("nessun campo da modificare", "has no fields"),
    // Accettazione parziale di una proposta di task.
    ProposalSelectionEmpty => ("scegli almeno un task da accettare", "select at least one task to accept"),
    ProposalTaskUnknown => (
        "il task \"{value}\" non fa parte della proposta",
        "task \"{value}\" is not in the proposal"
    ),
    ProposalDependencyExcluded => (
        "dipendenza esclusa dalla selezione ({value}): accetta anche il task da cui dipende",
        "dependency left out of the selection ({value}): select the task it depends on too"
    ),
    // Progetto (roadmap, obiettivi, backlog, decisioni) e sue proposte.
    ProjectDisabled => (
        "il Progetto e' spento per questo workspace: attivalo nelle impostazioni",
        "the Project is disabled for this workspace: the user can enable it in the workspace settings"
    ),
    ProjectIdInvalid => (
        "id non valido: {value} (lettere minuscole, cifre e '-', max {max} caratteri)",
        "invalid id \"{value}\" (lowercase letters, digits and '-', 1..={max} characters, not starting with '-')"
    ),
    ProjectIdDuplicate => ("id gia' in uso: {value}", "id already in use: {value}"),
    ProjectFieldMissing => ("campo obbligatorio mancante: {value}", "{value} is missing"),
    ProjectFieldTooLong => (
        "campo troppo lungo: {value} (max {max} caratteri)",
        "{value} is too long (max {max} characters)"
    ),
    ProjectDateInvalid => ("data non valida: {value} (usa AAAA-MM-GG)", "invalid date: {value} (use YYYY-MM-DD)"),
    ProjectPatchEmpty => ("nessun campo da modificare", "set has no fields to change"),
    ProjectOpsEmpty => ("la proposta non contiene operazioni", "operations is empty"),
    ProjectOpsTooMany => (
        "troppe operazioni nella proposta (max {max})",
        "too many operations in one proposal (max {max})"
    ),
    ProjectLimitReached => (
        "limite raggiunto: {value} (max {max})",
        "too many {value} in the project (max {max}): remove some first"
    ),
    ProjectProposalsTooMany => (
        "troppe proposte in attesa (max {max})",
        "too many pending project proposals (max {max}): wait for the user to approve or discard some"
    ),
    ProjectProposalNotFound => ("proposta non trovata: {value}", "project proposal not found: {value}"),
    ProjectMilestoneNotFound => ("milestone non trovata: {value}", "milestone not found: {value}"),
    ProjectGoalNotFound => ("obiettivo non trovato: {value}", "goal not found: {value}"),
    ProjectBacklogItemNotFound => ("elemento del backlog non trovato: {value}", "backlog item not found: {value}"),
    ProjectDecisionNotFound => ("decisione non trovata: {value}", "decision not found: {value}"),
    ProjectMilestoneFrozen => (
        "la milestone {value} e' congelata: perimetro e data cambiano solo con una ripianificazione (replan) motivata",
        "milestone {value} is frozen: its goals and target_date change only with an explicit replan with a reason"
    ),
    ProjectReplanUnneeded => (
        "ripianificazione inutile: l'operazione non tocca una milestone congelata",
        "replan is only for changes to the goals or target_date of a frozen milestone: remove it"
    ),
    ProjectMilestoneTransition => (
        "cambio di stato non ammesso per la milestone {value}",
        "milestone state change not allowed: {value} (draft -> frozen, frozen -> draft, draft or frozen -> done)"
    ),
    ProjectMilestoneHasGoals => (
        "la milestone {value} contiene obiettivi: spostali o rimuovili prima",
        "milestone {value} still has goals: move or remove them first"
    ),
    ProjectGoalReferenced => (
        "l'obiettivo {value} e' collegato ad altri elementi: portalo a dropped invece di rimuoverlo",
        "goal {value} is still referenced by tasks, backlog items or decisions: set its state to dropped instead"
    ),
    ProjectItemNotFound => (
        "nessun elemento del progetto con id {value}",
        "no milestone, goal, backlog item or decision with id {value}"
    ),
    ProjectGoalNotOpen => (
        "l'obiettivo {value} non e' aperto: si collegano task solo a obiettivi aperti",
        "goal {value} is not open: link tasks only to open goals"
    ),
    ProjectRoadmapOrderInvalid => (
        "ordine della roadmap non valido: elenca ogni milestone una sola volta",
        "invalid roadmap order: list every milestone id exactly once"
    ),
    ProjectDecisionSuperseded => (
        "la decisione {value} e' gia' sostituita",
        "decision {value} is already superseded"
    ),
    ProjectDecisionSelf => (
        "una decisione non puo' sostituire se stessa: {value}",
        "a decision cannot supersede itself: {value}"
    ),
    ProjectDecisionGoalsTooMany => (
        "troppi obiettivi collegati alla decisione (max {max})",
        "too many goals linked to the decision (max {max})"
    ),
}

/// Lista di regole di permesso a cui appartiene un errore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleList {
    Allow,
    Deny,
}

/// Dove, nella proposta, e' stato trovato l'errore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// Voce `launches[i]`.
    Launch(usize),
    /// Voce `repos['chiave']`.
    Repo(String),
    /// Lista `worker_allow` / `worker_deny`.
    Rules(RuleList),
    /// Voce `operations[i]` di una proposta di progetto.
    Operation(usize),
}

impl Scope {
    fn prefix(&self, english: bool) -> String {
        match self {
            Scope::Launch(index) => format!("launches[{index}]: "),
            Scope::Repo(key) => format!("repos['{key}']: "),
            Scope::Operation(index) => format!("operations[{index}]: "),
            Scope::Rules(RuleList::Allow) => if english { "worker_allow: " } else { "Consentiti: " }.to_string(),
            Scope::Rules(RuleList::Deny) => if english { "worker_deny: " } else { "Vietati: " }.to_string(),
        }
    }
}

/// Valore rifiutato: codice, parametri del messaggio e contesto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    code: ErrorCode,
    scope: Option<Scope>,
    /// Agente di `worker_agents` a cui appartiene l'errore.
    agent: Option<String>,
    max: Option<usize>,
    min: Option<usize>,
    value: Option<String>,
}

impl ValidationError {
    pub fn new(code: ErrorCode) -> Self {
        Self { code, scope: None, agent: None, max: None, min: None, value: None }
    }

    /// Limite superiore citato nel messaggio (`{max}`).
    pub fn max(mut self, max: usize) -> Self {
        self.max = Some(max);
        self
    }

    /// Limite inferiore citato nel messaggio (`{min}`).
    pub fn min(mut self, min: usize) -> Self {
        self.min = Some(min);
        self
    }

    /// Valore rifiutato (o dettaglio) citato nel messaggio (`{value}`).
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Lo stesso errore senza citare il valore: per cio' che arriva da un file non fidato.
    pub fn without_value(mut self) -> Self {
        self.value = self.value.map(|_| HIDDEN_VALUE.to_string());
        self
    }

    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// Colloca l'errore in una voce di `launches`.
    pub fn in_launch(self, index: usize) -> Self {
        self.in_scope(Scope::Launch(index))
    }

    /// Colloca l'errore in una voce di `repos`.
    pub fn in_repo(self, key: &str) -> Self {
        self.in_scope(Scope::Repo(key.to_string()))
    }

    /// Colloca l'errore in una voce di `operations` (proposta di progetto).
    pub fn in_operation(self, index: usize) -> Self {
        self.in_scope(Scope::Operation(index))
    }

    /// Colloca l'errore in una delle liste di regole di permesso.
    pub fn in_rules(self, list: RuleList) -> Self {
        self.in_scope(Scope::Rules(list))
    }

    /// Colloca l'errore fra le impostazioni di un agente (`worker_agents`),
    /// davanti all'eventuale lista di regole in cui e' stato trovato.
    pub fn in_agent(mut self, agent_id: &str) -> Self {
        self.agent = Some(agent_id.to_string());
        self
    }

    fn in_scope(mut self, scope: Scope) -> Self {
        self.scope = Some(scope);
        self
    }

    /// Messaggio per l'interfaccia.
    pub fn message_it(&self) -> String {
        self.render(false)
    }

    /// Messaggio per gli strumenti MCP (letto dal modello).
    pub fn message_en(&self) -> String {
        self.render(true)
    }

    fn render(&self, english: bool) -> String {
        let (it, en) = self.code.templates();
        let mut text = if english { en } else { it }.to_string();
        for (placeholder, param) in
            [(PLACEHOLDER_MAX, self.max.map(|n| n.to_string())), (PLACEHOLDER_MIN, self.min.map(|n| n.to_string()))]
        {
            if let Some(param) = param {
                text = text.replace(placeholder, &param);
            }
        }
        if let Some(value) = &self.value {
            text = text.replace(PLACEHOLDER_VALUE, value);
        }
        let scope = self.scope.as_ref().map(|scope| scope.prefix(english)).unwrap_or_default();
        let agent = self.agent.as_ref().map(|id| format!("{AGENT_PREFIX}['{id}']: ")).unwrap_or_default();
        format!("{agent}{scope}{text}")
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message_it())
    }
}

impl std::error::Error for ValidationError {}

/// I comandi dell'interfaccia riportano gli errori come testo italiano.
impl From<ValidationError> for String {
    fn from(e: ValidationError) -> String {
        e.message_it()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(code: ErrorCode) -> ValidationError {
        ValidationError::new(code).max(7).min(2).value("val")
    }

    #[test]
    fn every_code_has_both_messages_with_all_parameters_filled() {
        for &code in ErrorCode::ALL {
            let e = sample(code);
            let (it, en) = (e.message_it(), e.message_en());
            for text in [&it, &en] {
                assert!(!text.is_empty(), "{code:?}");
                assert!(!text.contains('{') && !text.contains('}'), "{code:?}: segnaposto non sostituito in {text:?}");
            }
            assert_ne!(it, en, "{code:?}: italiano e inglese coincidono");
        }
    }

    #[test]
    fn the_code_list_has_no_duplicates() {
        let mut seen = std::collections::HashSet::new();
        for &code in ErrorCode::ALL {
            assert!(seen.insert(code), "{code:?} duplicato");
        }
    }

    #[test]
    fn parameters_appear_in_the_messages() {
        let e = ValidationError::new(ErrorCode::E2eTimeoutInvalid).min(1).max(60);
        assert_eq!(e.message_it(), "timeout E2E non valido (da 1 a 60 minuti)");
        assert_eq!(e.message_en(), "invalid e2e timeout_min (from 1 to 60 minutes)");
        let e = ValidationError::new(ErrorCode::BaseBranchInvalid).value("a b");
        assert_eq!(e.message_it(), "branch base non valido: a b");
        assert_eq!(e.message_en(), "invalid base_branch: a b");
    }

    #[test]
    fn a_hidden_value_leaves_the_rest_of_the_message() {
        let e = sample(ErrorCode::PermissionRuleTooLong).in_rules(RuleList::Allow).without_value();
        assert_eq!(e.message_it(), "Consentiti: regola \"…\": piu' lunga di 7 caratteri");
        let e = ValidationError::new(ErrorCode::LaunchNameMissing);
        assert_eq!(e.clone().without_value(), e);
    }

    #[test]
    fn scope_prefixes_both_languages() {
        let e = ValidationError::new(ErrorCode::LaunchNameMissing).in_launch(2);
        assert_eq!(
            (e.message_it().as_str(), e.message_en().as_str()),
            ("launches[2]: nome avvio mancante", "launches[2]: launch name is missing")
        );
        let e = ValidationError::new(ErrorCode::ProjectGoalNotFound).value("g1").in_operation(3);
        assert_eq!(
            (e.message_it().as_str(), e.message_en().as_str()),
            ("operations[3]: obiettivo non trovato: g1", "operations[3]: goal not found: g1")
        );
        let e = ValidationError::new(ErrorCode::ContainerRootInvalid).in_repo("api");
        assert_eq!(e.message_en(), "repos['api']: invalid container_root");
        let e = ValidationError::new(ErrorCode::PermissionRulesTooMany).max(100).in_rules(RuleList::Deny);
        assert_eq!(e.message_it(), "Vietati: troppe regole (massimo 100)");
        assert_eq!(e.message_en(), "worker_deny: too many rules (max 100)");
    }

    #[test]
    fn the_agent_prefix_goes_before_any_other_scope() {
        let e =
            ValidationError::new(ErrorCode::PermissionRulesTooMany).max(100).in_rules(RuleList::Allow).in_agent("x");
        assert_eq!(e.message_en(), "worker_agents['x']: worker_allow: too many rules (max 100)");
        assert_eq!(e.message_it(), "worker_agents['x']: Consentiti: troppe regole (massimo 100)");
        let e = ValidationError::new(ErrorCode::ModelNotForAgent).value("m").in_agent("x");
        assert_eq!(e.message_en(), "worker_agents['x']: model not accepted by the agent: m");
    }

    #[test]
    fn converts_to_the_italian_text_for_the_interface() {
        let e = ValidationError::new(ErrorCode::LaunchNotFound);
        assert_eq!(e.to_string(), "avvio non trovato");
        assert_eq!(String::from(e), "avvio non trovato");
    }

    #[test]
    fn a_value_with_placeholders_is_not_expanded_twice() {
        let e = ValidationError::new(ErrorCode::BaseBranchInvalid).value("{max}");
        assert_eq!(e.message_en(), "invalid base_branch: {max}");
    }
}
