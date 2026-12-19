//! Le richieste che aspettano la conferma dell'utente (puro). Una conferma vale per una
//! richiesta, una volta sola, e scade. Il modello puo' solo aggiungerne: le toglie l'utente
//! dal pannello, o il tempo.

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
        let at = self.0.iter().position(|p| p.expires_at > now && decision.replaces(&p.decision))?;
        Some(self.0.swap_remove(at))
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
        Pending { id: id.into(), decision, seen: "visto".into(), expires_at }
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
        assert_eq!(requests.take_replaced(&discard, 0).map(|p| p.id), Some("2".into()));
        assert_eq!(requests.take("2", 0), Taken::Unknown);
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
