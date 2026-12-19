//! Le richieste che aspettano la conferma dell'utente (puro). Una conferma vale per una
//! richiesta, una volta sola, e scade. Il modello puo' solo aggiungerne: le toglie l'utente
//! dal pannello, o il tempo. Quelle aperte dall'app cadono anche quando la loro proposta viene
//! decisa altrove.

use super::decisions::Decision;

/// Quanto vale una richiesta.
pub const REQUEST_TTL_MS: i64 = 5 * 60 * 1000;
/// Richieste aperte insieme: oltre, l'utente non potrebbe leggerle davvero.
pub const OPEN_MAX: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    /// L'elemento della conversazione che la mostra.
    pub id: String,
    pub decision: Decision,
    /// L'impronta di cio' che l'utente legge: se cambia, la conferma decade.
    pub seen: String,
    pub expires_at: i64,
    /// L'ha aperta l'app per annunciare una proposta, non il modello.
    pub announced: bool,
}

#[derive(Default)]
pub struct Requests(Vec<Pending>);

/// Cosa resta di una richiesta quando la si conferma.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    Valid(Pending),
    Expired,
    /// Mai esistita o gia' usata.
    Unknown,
}

impl Requests {
    pub fn is_full(&self, now: i64) -> bool {
        self.0.iter().filter(|pending| pending.expires_at > now).count() >= OPEN_MAX
    }

    /// La stessa richiesta e' gia' davanti all'utente: chiederla ancora non ne apre un'altra.
    pub fn already_open(&self, decision: &Decision, seen: &str, now: i64) -> bool {
        self.0.iter().any(|p| p.expires_at > now && p.decision == *decision && p.seen == seen)
    }

    /// Toglie la richiesta ancora aperta di cui `decision` prende il posto.
    pub fn take_replaced(&mut self, decision: &Decision, now: i64) -> Option<Pending> {
        let at = self.rival_at(decision, now)?;
        Some(self.0.swap_remove(at))
    }

    /// Su cio' che `decision` decide c'e' gia' una scelta davanti all'utente.
    pub fn has_rival(&self, decision: &Decision, now: i64) -> bool {
        self.rival_at(decision, now).is_some()
    }

    fn rival_at(&self, decision: &Decision, now: i64) -> Option<usize> {
        self.0.iter().position(|p| p.expires_at > now && decision.replaces(&p.decision))
    }

    /// Toglie gli annunci delle proposte di `workspace_id` che non sono piu' da decidere.
    pub fn take_decided(&mut self, workspace_id: &str, is_pending: impl Fn(&str) -> bool) -> Vec<Pending> {
        let is_decided = |pending: &Pending| match &pending.decision {
            Decision::DecideProposal { workspace_id: of, id, .. } => {
                pending.announced && of == workspace_id && !is_pending(id)
            }
            _ => false,
        };
        let (decided, open) = std::mem::take(&mut self.0).into_iter().partition(is_decided);
        self.0 = open;
        decided
    }

    pub fn add(&mut self, pending: Pending) {
        self.0.push(pending);
    }

    /// Toglie la richiesta: da qui in poi non la si puo' piu' confermare.
    pub fn take(&mut self, id: &str, now: i64) -> Taken {
        let Some(at) = self.0.iter().position(|pending| pending.id == id) else { return Taken::Unknown };
        let pending = self.0.swap_remove(at);
        if pending.expires_at > now {
            Taken::Valid(pending)
        } else {
            Taken::Expired
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::decisions::ProposalChoice;

    fn pending(id: &str, expires_at: i64) -> Pending {
        let decision = Decision::ResumeQueue { workspace_id: id.into() };
        Pending { id: id.into(), decision, seen: "visto".into(), expires_at, announced: false }
    }

    #[test]
    fn a_request_is_taken_once() {
        let mut requests = Requests::default();
        requests.add(pending("1", 100));
        assert_eq!(requests.take("2", 0), Taken::Unknown);
        assert_eq!(requests.take("1", 99), Taken::Valid(pending("1", 100)));
        assert_eq!(requests.take("1", 99), Taken::Unknown);
    }

    #[test]
    fn a_late_confirmation_finds_the_request_expired() {
        let mut requests = Requests::default();
        requests.add(pending("1", 100));
        assert_eq!(requests.take("1", 100), Taken::Expired);
        assert_eq!(requests.take("1", 0), Taken::Unknown);
    }

    #[test]
    fn insisting_does_not_open_a_second_request() {
        let mut requests = Requests::default();
        requests.add(pending("1", 100));
        let decision = pending("1", 0).decision;
        assert!(requests.already_open(&decision, "visto", 50));
        assert!(!requests.already_open(&decision, "cambiato", 50));
        assert!(!requests.already_open(&decision, "visto", 100));
    }

    #[test]
    fn a_proposal_has_one_open_decision() {
        let decide = |id: &str, choice| Decision::DecideProposal { workspace_id: "w".into(), id: id.into(), choice };
        let mut requests = Requests::default();
        requests.add(pending("1", 100));
        requests.add(Pending { decision: decide("p1", ProposalChoice::Accept), ..pending("2", 100) });
        let discard = decide("p1", ProposalChoice::Discard);
        assert_eq!(requests.take_replaced(&decide("p2", ProposalChoice::Discard), 0), None);
        assert_eq!(requests.take_replaced(&pending("1", 0).decision, 0), None);
        assert_eq!(requests.take_replaced(&discard, 100), None, "scaduta");
        assert!(requests.has_rival(&discard, 0) && !requests.has_rival(&discard, 100));
        assert_eq!(requests.take_replaced(&discard, 0).map(|p| p.id), Some("2".into()));
        assert_eq!(requests.take("2", 0), Taken::Unknown);
    }

    #[test]
    fn only_the_announcement_of_a_decided_proposal_is_taken() {
        let decide = |workspace: &str, id: &str| Decision::DecideProposal {
            workspace_id: workspace.into(),
            id: id.into(),
            choice: ProposalChoice::Accept,
        };
        let announced = |id: &str, decision| Pending { decision, announced: true, ..pending(id, 100) };
        let mut requests = Requests::default();
        requests.add(announced("decisa", decide("w", "p1")));
        requests.add(announced("da decidere", decide("w", "p2")));
        requests.add(announced("di un altro workspace", decide("altro", "p1")));
        requests.add(Pending { decision: decide("w", "p1"), ..pending("chiesta al modello", 100) });
        requests.add(pending("w", 100));
        let decided = requests.take_decided("w", |id| id == "p2");
        assert_eq!(decided.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["decisa"]);
        assert_eq!(requests.0.len(), 4);
    }

    #[test]
    fn the_open_requests_are_bounded_and_the_expired_do_not_count() {
        let mut requests = Requests::default();
        for id in 0..OPEN_MAX {
            assert!(!requests.is_full(0));
            requests.add(pending(&id.to_string(), 100));
        }
        assert!(requests.is_full(0) && !requests.is_full(100));
    }
}
