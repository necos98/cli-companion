//! Cancello delle notifiche: decide quali eventi ammettere e come riscriverli
//! prima che vadano all'handler e al frontend. Logica PURA: niente `AppHandle`,
//! niente globali, il tempo entra come argomento.

use super::wire::{
    is_valid_tab_id, NotifyPayload, EVENT_CHAT, EVENT_FINISHED, EVENT_NEEDS_INPUT, EVENT_PERMISSION_REQUEST,
    EVENT_QUESTION,
};
use crate::agents::WaitKind;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Dopo un `permission-request` il `needs-input` di tipo permesso per lo
/// stesso tab (puo' arrivare dopo alcuni secondi) e' un duplicato. La finestra
/// riparte quando l'app rilascia la richiesta (`permission_released`): la
/// richiesta puo' restare in attesa di una card della chat per minuti e il
/// dialogo dell'agente, col suo `needs-input`, compare solo dopo. Vale anche per
/// `question`: il dialogo che ne segue porta un permesso o una domanda.
const PERMISSION_DEDUPE: Duration = Duration::from_secs(60);
/// Tab ricordati al massimo: oltre, la memoria si svuota.
const MAX_TRACKED_TABS: usize = 256;

/// L'ultima richiesta segnalata di un tab.
struct Recent {
    kind: WaitKind,
    at: Instant,
}

/// Stato del cancello: i tab con un `permission-request` o un `question` recente.
#[derive(Default)]
pub(super) struct NotifyGate {
    recent_requests: HashMap<String, Recent>,
}

impl NotifyGate {
    /// `None` = scartato. `Some` = ammesso, con il segreto tolto (al frontend
    /// non deve arrivare) e `permission-request` e `question` riscritti in `needs-input`.
    /// Si ammette solo un evento con un tab valido e il segreto di QUEL tab
    /// (`authentic(tab, segreto)`): senza, non e' di un figlio del terminale
    /// del tab e non va ne' all'handler ne' al frontend.
    pub(super) fn admit(
        &mut self,
        mut payload: NotifyPayload,
        authentic: impl FnOnce(&str, &str) -> bool,
        now: Instant,
    ) -> Option<NotifyPayload> {
        let proven = match (payload.tab_id.as_deref(), payload.token.as_deref()) {
            (Some(tab), Some(secret)) => is_valid_tab_id(tab) && !secret.is_empty() && authentic(tab, secret),
            _ => false,
        };
        if !proven {
            return None;
        }
        payload.token = None;
        let asks = request_kind(&payload);
        let waits = asks.or_else(|| payload.wait_kind().filter(|_| payload.event == EVENT_NEEDS_INPUT));
        let tab = payload.tab_id.as_deref().unwrap_or_default();
        // Un `question` e il permesso di uno strumento sono sempre richieste nuove.
        let may_repeat =
            asks.is_none() || (payload.event == EVENT_PERMISSION_REQUEST && asks == Some(WaitKind::Question));
        if may_repeat && waits.is_some_and(|kind| self.seen(tab, kind, now)) {
            // Gia' segnalato con il dettaglio.
            return None;
        }
        if let Some(kind) = asks {
            // Per il resto dell'app e' un `needs-input` con il dettaglio.
            self.note(tab, kind, now);
            payload.event = EVENT_NEEDS_INPUT.to_string();
            payload.set_wait_kind(asks);
        }
        Some(payload)
    }

    /// L'app ha risposto alla richiesta del tab (con o senza una decisione): il
    /// `needs-input` che ne segue e' lo stesso.
    pub(super) fn request_released(&mut self, tab: &str, kind: WaitKind, now: Instant) {
        self.note(tab, kind, now);
    }

    fn note(&mut self, tab: &str, kind: WaitKind, now: Instant) {
        self.recent_requests.retain(|_, recent| now.saturating_duration_since(recent.at) < PERMISSION_DEDUPE);
        if self.recent_requests.len() >= MAX_TRACKED_TABS {
            self.recent_requests.clear();
        }
        self.recent_requests.insert(tab.to_string(), Recent { kind, at: now });
    }

    /// Un'attesa `kind` del tab ripete la richiesta gia' segnalata? Dopo un permesso
    /// solo un permesso; dopo una domanda anche il dialogo con cui l'agente la pone.
    fn seen(&self, tab: &str, kind: WaitKind, now: Instant) -> bool {
        self.recent_requests.get(tab).is_some_and(|recent| {
            let same = kind == WaitKind::Permission || (kind == WaitKind::Question && recent.kind == kind);
            same && now.saturating_duration_since(recent.at) < PERMISSION_DEDUPE
        })
    }
}

/// Cosa chiede un evento che puo' aspettare la risposta dell'app: un permesso o, se lo
/// strumento stesso interroga l'utente, una domanda. `None` = non chiede nulla.
pub(super) fn request_kind(payload: &NotifyPayload) -> Option<WaitKind> {
    match payload.event.as_str() {
        EVENT_QUESTION => Some(WaitKind::Question),
        EVENT_PERMISSION_REQUEST if payload.wait_kind() == Some(WaitKind::Question) => Some(WaitKind::Question),
        EVENT_PERMISSION_REQUEST => Some(WaitKind::Permission),
        _ => None,
    }
}

/// `finished` che non e' una vera fine: lo stop e' stato bloccato (il worker
/// continua) o la sessione aspetta lavoro in background e riprendera' da
/// sola. Al frontend non va, altrimenti ding e "finito" sarebbero falsi.
fn is_paused_stop(payload: &NotifyPayload, blocked: bool) -> bool {
    payload.event == EVENT_FINISHED && (blocked || payload.background_work.unwrap_or(0) > 0)
}

/// L'evento ammesso va emesso verso il frontend? I frame della chat no: sono
/// per la sessione chat del tab e hanno un loro canale.
pub(super) fn forwards_to_frontend(payload: &NotifyPayload, blocked: bool) -> bool {
    payload.event != EVENT_CHAT && !is_paused_stop(payload, blocked)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Segreti dei tab noti ai test: ognuno vale solo per il suo tab.
    const TOKEN: &str = "secret";
    const TOKEN_T2: &str = "secret-2";

    fn authentic(tab: &str, secret: &str) -> bool {
        match tab {
            "t1" => secret == TOKEN,
            "t2" => secret == TOKEN_T2,
            _ => false,
        }
    }

    fn token_of(tab: &str) -> Option<&'static str> {
        match tab {
            "t1" => Some(TOKEN),
            "t2" => Some(TOKEN_T2),
            _ => None,
        }
    }

    fn payload(event: &str, tab: Option<&str>, token: Option<&str>) -> NotifyPayload {
        NotifyPayload {
            event: event.to_string(),
            agent: "fake".to_string(),
            tab_id: tab.map(str::to_string),
            agent_session_id: None,
            notification_type: None,
            message: None,
            token: token.map(str::to_string),
            stop_hook_active: None,
            background_work: None,
            source: None,
            reason: None,
            transcript_path: None,
            tool_name: None,
            tool_summary: None,
            tool_summary_complete: false,
            chat: None,
            question: None,
            call: None,
        }
    }

    /// Evento del tab `tab` con il suo segreto.
    fn from_tab(event: &str, tab: &str) -> NotifyPayload {
        payload(event, Some(tab), token_of(tab))
    }

    fn prompt(tab: &str) -> NotifyPayload {
        let mut p = from_tab("needs-input", tab);
        p.set_wait_kind(Some(WaitKind::Permission));
        p
    }

    #[test]
    fn events_without_a_valid_secret_are_dropped() {
        let mut gate = NotifyGate::default();
        let now = Instant::now();
        for token in [None, Some(""), Some("wrong"), Some("SECRET"), Some("secret ")] {
            assert_eq!(gate.admit(payload("finished", Some("t1"), token), authentic, now), None, "{token:?}");
        }
        // Un segreto vuoto non arriva al verificatore, anche se ammettesse tutto.
        assert_eq!(gate.admit(payload("finished", Some("t1"), Some("")), |_, _| true, now), None);
        assert_eq!(gate.admit(payload("finished", Some("t1"), None), |_, _| true, now), None);
        // Un evento scartato non lascia traccia nel cancello.
        let mut rejected = payload("permission-request", Some("t1"), Some("wrong"));
        rejected.tool_name = Some("tool".into());
        assert_eq!(gate.admit(rejected, authentic, now), None);
        assert_eq!(gate.admit(prompt("t1"), authentic, now).map(|p| p.event), Some("needs-input".into()));
    }

    #[test]
    fn the_secret_of_another_tab_is_dropped() {
        let mut gate = NotifyGate::default();
        let now = Instant::now();
        // Segreto giusto, ma di un altro tab; tab sconosciuto; id non valido.
        for (tab, token) in [("t1", TOKEN_T2), ("t2", TOKEN), ("t3", TOKEN), ("a b", TOKEN), ("", TOKEN)] {
            let p = payload("finished", Some(tab), Some(token));
            assert_eq!(gate.admit(p, authentic, now), None, "{tab:?}");
        }
        // Un id non valido non arriva nemmeno al verificatore.
        let p = payload("finished", Some("a b"), Some(TOKEN));
        assert_eq!(gate.admit(p, |_, _| true, now), None);
    }

    #[test]
    fn events_without_a_tab_are_dropped() {
        let mut gate = NotifyGate::default();
        let now = Instant::now();
        assert_eq!(gate.admit(payload("finished", None, Some(TOKEN)), |_, _| true, now), None);
        assert_eq!(gate.admit(payload("permission-request", None, Some(TOKEN)), |_, _| true, now), None);
        assert!(gate.recent_requests.is_empty());
    }

    #[test]
    fn the_verifier_receives_the_tab_and_the_secret_of_the_event() {
        let mut gate = NotifyGate::default();
        let mut seen = Vec::new();
        let out = gate.admit(
            payload("finished", Some("t2"), Some(TOKEN_T2)),
            |tab, secret| {
                seen.push((tab.to_string(), secret.to_string()));
                true
            },
            Instant::now(),
        );
        assert!(out.is_some());
        assert_eq!(seen, vec![("t2".to_string(), TOKEN_T2.to_string())]);
    }

    #[test]
    fn admitted_events_lose_the_token_and_keep_the_rest() {
        let mut gate = NotifyGate::default();
        let mut p = from_tab("finished", "t1");
        p.message = Some("m".into());
        p.background_work = Some(0);
        let out = gate.admit(p.clone(), authentic, Instant::now()).unwrap();
        assert_eq!(out.token, None);
        assert_eq!(NotifyPayload { token: None, ..p }, out);
    }

    #[test]
    fn permission_request_becomes_a_permission_wait() {
        let mut gate = NotifyGate::default();
        let mut p = from_tab("permission-request", "t1");
        p.message = Some("Permesso richiesto".into());
        p.tool_name = Some("tool".into());
        let out = gate.admit(p, authentic, Instant::now()).unwrap();
        assert_eq!(out.event, "needs-input");
        assert_eq!(out.wait_kind(), Some(WaitKind::Permission));
        assert_eq!((out.message.as_deref(), out.tool_name.as_deref()), (Some("Permesso richiesto"), Some("tool")));
        assert_eq!(out.token, None);
    }

    #[test]
    fn duplicate_permission_wait_is_dropped_within_the_window_only() {
        let mut gate = NotifyGate::default();
        let t0 = Instant::now();
        // Nessun permission-request prima: il needs-input passa.
        assert!(gate.admit(prompt("t1"), authentic, t0).is_some());
        gate.admit(from_tab("permission-request", "t1"), authentic, t0).unwrap();
        assert_eq!(gate.admit(prompt("t1"), authentic, t0 + Duration::from_secs(6)), None);
        assert_eq!(gate.admit(prompt("t1"), authentic, t0 + Duration::from_secs(59)), None);
        // Scaduta la finestra: e' una richiesta nuova.
        assert!(gate.admit(prompt("t1"), authentic, t0 + PERMISSION_DEDUPE).is_some());
    }

    #[test]
    fn the_dedupe_window_restarts_when_the_request_is_released() {
        let mut gate = NotifyGate::default();
        let t0 = Instant::now();
        gate.admit(from_tab("permission-request", "t1"), authentic, t0).unwrap();
        // La card della chat ha trattenuto la richiesta oltre la finestra.
        let released = t0 + PERMISSION_DEDUPE + Duration::from_secs(120);
        gate.request_released("t1", WaitKind::Permission, released);
        // Il dialogo del terminale compare ora: il suo needs-input e' un duplicato.
        assert_eq!(gate.admit(prompt("t1"), authentic, released + Duration::from_secs(3)), None);
        // Solo per quel tab, e non oltre la nuova finestra.
        assert!(gate.admit(prompt("t2"), authentic, released).is_some());
        assert!(gate.admit(prompt("t1"), authentic, released + PERMISSION_DEDUPE).is_some());
    }

    #[test]
    fn the_dialog_of_a_question_is_not_announced_twice() {
        let mut gate = NotifyGate::default();
        let t0 = Instant::now();
        let question = gate.admit(from_tab("question", "t1"), authentic, t0).unwrap();
        assert_eq!((question.event.as_str(), question.wait_kind()), ("needs-input", Some(WaitKind::Question)));
        let released = t0 + PERMISSION_DEDUPE + Duration::from_secs(600);
        gate.request_released("t1", WaitKind::Question, released);
        // Il terminale pone la stessa domanda: con un permesso, una notifica di permesso o di modulo.
        let mut tool = from_tab("permission-request", "t1");
        tool.set_wait_kind(Some(WaitKind::Question));
        let mut form = from_tab("needs-input", "t1");
        form.set_wait_kind(Some(WaitKind::Question));
        for repeated in [tool.clone(), prompt("t1"), form] {
            assert_eq!(gate.admit(repeated, authentic, released + Duration::from_secs(6)), None);
        }
        // Un'altra domanda e il permesso di un altro strumento sono nuovi.
        assert!(gate.admit(from_tab("question", "t1"), authentic, released).is_some());
        let permission = gate.admit(from_tab("permission-request", "t1"), authentic, released).unwrap();
        assert_eq!(permission.wait_kind(), Some(WaitKind::Permission));
        // Senza un `question` prima, lo strumento che chiede si annuncia come domanda.
        let asked = gate.admit(tool, authentic, released + PERMISSION_DEDUPE).unwrap();
        assert_eq!((asked.event.as_str(), asked.wait_kind()), ("needs-input", Some(WaitKind::Question)));
    }

    #[test]
    fn dedupe_is_per_tab_and_only_for_permission_waits() {
        let mut gate = NotifyGate::default();
        let t0 = Instant::now();
        gate.admit(from_tab("permission-request", "t1"), authentic, t0).unwrap();
        // Altro tab, altro tipo di notifica, altro evento: passano.
        assert!(gate.admit(prompt("t2"), authentic, t0).is_some());
        let mut idle = from_tab("needs-input", "t1");
        idle.set_wait_kind(Some(WaitKind::Idle));
        assert!(gate.admit(idle, authentic, t0).is_some());
        // Il nome grezzo di un agente non e' il tipo neutro del protocollo.
        let mut raw = from_tab("needs-input", "t1");
        raw.notification_type = Some("permission_request".into());
        assert!(gate.admit(raw, authentic, t0).is_some());
        assert!(gate.admit(from_tab("needs-input", "t1"), authentic, t0).is_some());
        assert!(gate.admit(from_tab("finished", "t1"), authentic, t0).is_some());
    }

    #[test]
    fn tracked_tabs_are_bounded() {
        let mut gate = NotifyGate::default();
        let t0 = Instant::now();
        for i in 0..MAX_TRACKED_TABS {
            gate.note(&format!("t{i}"), WaitKind::Permission, t0);
        }
        assert_eq!(gate.recent_requests.len(), MAX_TRACKED_TABS);
        // Pieno e nessuno scaduto: si svuota e riparte dal nuovo.
        gate.note("new", WaitKind::Permission, t0);
        assert_eq!(gate.recent_requests.len(), 1);
        assert!(gate.seen("new", WaitKind::Permission, t0) && !gate.seen("t0", WaitKind::Permission, t0));
        // Pieno ma con voci scadute: si scartano solo quelle.
        let mut gate = NotifyGate::default();
        for i in 0..MAX_TRACKED_TABS {
            gate.note(&format!("t{i}"), WaitKind::Permission, t0);
        }
        let later = t0 + PERMISSION_DEDUPE;
        gate.note("new", WaitKind::Permission, later);
        assert_eq!(gate.recent_requests.len(), 1);
        // La rimozione dei vecchi lascia i recenti.
        gate.note("t9", WaitKind::Permission, later + Duration::from_secs(1));
        let soon = later + Duration::from_secs(1);
        assert!(["new", "t9"].iter().all(|tab| gate.seen(tab, WaitKind::Permission, soon)));
    }

    #[test]
    fn paused_stop_is_not_forwarded_to_frontend() {
        let mut p = payload("finished", Some("t"), None);
        assert!(forwards_to_frontend(&p, false));
        assert!(!forwards_to_frontend(&p, true));
        p.background_work = Some(0);
        assert!(forwards_to_frontend(&p, false));
        p.background_work = Some(2);
        assert!(!forwards_to_frontend(&p, false));
        // Solo `finished`: gli altri eventi passano sempre.
        let mut n = payload("needs-input", Some("t"), None);
        n.background_work = Some(2);
        assert!(forwards_to_frontend(&n, true));
    }

    #[test]
    fn chat_frames_are_admitted_like_any_event_but_never_forwarded() {
        let mut gate = NotifyGate::default();
        let mut frame = from_tab(EVENT_CHAT, "t1");
        frame.chat = Some(serde_json::json!({"k": 1}));
        let admitted = gate.admit(frame.clone(), authentic, Instant::now()).unwrap();
        assert_eq!((admitted.token.clone(), admitted.chat.clone()), (None, frame.chat.clone()));
        assert!(!forwards_to_frontend(&admitted, false));
        frame.token = Some("wrong".into());
        assert_eq!(gate.admit(frame, authentic, Instant::now()), None);
    }
}
