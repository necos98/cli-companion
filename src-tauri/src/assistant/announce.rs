//! Le proposte di task che l'app annuncia da sola a chi sta parlando con l'assistente. Apre la
//! stessa richiesta che aprirebbe il modello, senza passare da lui; eseguirla resta di `confirm`.

use super::decisions::{describe, Decision, ProposalChoice, PROPOSAL_DECIDED};
use super::desk::TOO_MANY;
use super::events::{AssistantRequestState, AssistantView};
use super::lock;
use super::service::{AssistantService, CLOSING, NOT_ENABLED};
use crate::board::BoardView;
use crate::control::find_proposal;

impl AssistantService {
    /// Mette davanti all'utente la richiesta di accettare la proposta, e restituisce la
    /// conversazione com'e' ora. Se la proposta e' gia' stata decisa, o se l'utente ha gia' una
    /// scelta aperta su di lei, non apre nulla.
    pub fn announce_proposal(&self, workspace_id: &str, id: &str) -> Result<AssistantView, String> {
        let choice = ProposalChoice::Accept;
        let decision = Decision::DecideProposal { workspace_id: workspace_id.to_string(), id: id.to_string(), choice };
        let description = describe(&*self.app, &decision);
        {
            let state = &mut *lock(&self.state);
            // Sotto il lock: chi revoca il consenso cancella le richieste subito dopo.
            if !self.app.is_enabled() {
                return Err(NOT_ENABLED.to_string());
            }
            if state.closed {
                return Err(CLOSING.to_string());
            }
            let now = self.app.now();
            let Some(description) = description.ok().filter(|_| !state.requests.has_rival(&decision, now)) else {
                return Ok(self.view());
            };
            if state.requests.is_full(now) {
                return Err(TOO_MANY.to_string());
            }
            let (title, recipient) = (&description.request.title, &description.request.recipient);
            // "Scartala" dopo l'annuncio arriva al modello, che non l'ha sentito.
            state.note(format!(
                "{title} ({recipient}): opened by the app, not by you, to tell the user that the proposal with id \
                 \"{id}\" has arrived. It waits for the user"
            ));
            self.open_request(state, decision, description, true);
        }
        // Decisa dopo la lettura e prima dell'apertura: nessun altro chiuderebbe la richiesta.
        if find_proposal(&*self.app, workspace_id, id).is_none() {
            self.close_decided(workspace_id, |open| open != id);
        }
        Ok(self.view())
    }

    /// Una coda e' cambiata. Arriva sotto i lock dell'automazione: non la si interroga.
    pub fn board_changed(&self, view: &BoardView) {
        self.close_decided(&view.workspace_id, |id| view.proposals.iter().any(|proposal| proposal.id == id));
    }

    /// Chiude gli annunci delle proposte che qualcuno ha gia' deciso o ritirato.
    fn close_decided(&self, workspace_id: &str, is_pending: impl Fn(&str) -> bool) {
        let state = &mut *lock(&self.state);
        for decided in state.requests.take_decided(workspace_id, is_pending) {
            let told = Some(PROPOSAL_DECIDED.to_string());
            let why = "not done: the proposal was decided or withdrawn elsewhere";
            self.settle(state, &decided.id, AssistantRequestState::Outdated, told, why);
        }
    }
}
