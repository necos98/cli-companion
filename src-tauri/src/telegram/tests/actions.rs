//! Le decisioni prese toccando un pulsante o scrivendo una risposta: cosa arriva
//! all'app, cosa legge l'utente e i casi in cui non deve succedere nulla.

use super::listening::Listening;
use super::*;
use crate::automation::AnswerError;
use crate::board::{BoardView, Proposal, SettingsProposal, TaskEvent, TaskSpec, TaskState, TaskStatus, WorkerActivity};
use crate::telegram::actions::log::{ActionKind, ActionLog, ActionOutcome};
use crate::telegram::actions::BUTTON_GONE;
use crate::workspaces::SettingsPatch;

const MINUTE: Duration = Duration::from_secs(60);

/// Cio' che l'utente fa sul telefono.
pub(super) enum Input<'a> {
    Write(&'a str),
    /// Tocca il pulsante con questo riferimento.
    Tap(&'a str),
}

/// Un bot in ascolto, con l'utente che tocca e scrive.
pub(super) struct Phone<'a> {
    pub(super) bench: &'a Bench,
    pub(super) listening: &'a Listening,
    receiver: Receiver<'a>,
    updates: i64,
}

impl<'a> Phone<'a> {
    pub(super) fn new(bench: &'a Bench, listening: &'a Listening) -> Self {
        Self { bench, listening, receiver: listening.receiver(), updates: 0 }
    }

    fn next_update(&mut self) -> i64 {
        self.updates += 1;
        self.updates
    }

    /// Cio' che arriva al bot in un giro solo, in quest'ordine.
    pub(super) fn together(&mut self, inputs: &[Input]) -> Vec<Outgoing> {
        let now = (self.bench.clock.reader())() / 1000;
        let mut updates = Vec::new();
        for input in inputs {
            let id = self.next_update();
            updates.push(match input {
                Input::Write(text) => message_at(id, USER_ID, text, now),
                Input::Tap(data) => tap_update(id, USER_ID, data),
            });
        }
        self.listening.outgoing(&mut self.receiver, json!(updates))
    }

    pub(super) fn write(&mut self, text: &str) -> Vec<Outgoing> {
        self.together(&[Input::Write(text)])
    }

    fn tap_as(&mut self, user_id: i64, data: &str) -> Vec<Outgoing> {
        let update = tap_update(self.next_update(), user_id, data);
        self.listening.outgoing(&mut self.receiver, json!([update]))
    }

    pub(super) fn tap(&mut self, data: &str) -> Vec<Outgoing> {
        self.tap_as(USER_ID, data)
    }

    /// Le conferme dei tocchi, con cio' che l'utente ha letto subito.
    fn notices(&self) -> Vec<Option<String>> {
        let acknowledged = self.listening.transport.calls("answerCallbackQuery");
        acknowledged.iter().map(|ack| ack["text"].as_str().map(str::to_string)).collect()
    }

    /// Il pulsante non porta a nulla, e chi l'ha toccato lo legge.
    pub(super) fn assert_gone(&mut self, data: &str) {
        self.assert_gone_saying(data, BUTTON_GONE);
    }

    pub(super) fn assert_gone_saying(&mut self, data: &str, notice: &str) {
        assert!(self.tap(data).is_empty());
        assert_eq!(self.notices().pop(), Some(Some(notice.to_string())));
        assert!(self.bench.app.decided().is_empty());
    }

    pub(super) fn log(&self) -> Vec<(ActionKind, ActionOutcome)> {
        let log = ActionLog::load(self.bench.dir.path().to_path_buf());
        log.entries().iter().map(|entry| (entry.action, entry.outcome)).collect()
    }
}

pub(super) fn text(outgoing: &Outgoing) -> String {
    outgoing.message.parts().into_iter().map(|part| part.plain).collect::<Vec<_>>().join("\n---\n")
}

pub(super) fn labels(outgoing: &Outgoing) -> Vec<String> {
    let rows = outgoing.keyboard.iter().flat_map(|keyboard| &keyboard.rows);
    rows.flatten().map(|button| button.label.clone()).collect()
}

/// Il riferimento del pulsante la cui scritta contiene `label`.
pub(super) fn button(outgoing: &Outgoing, label: &str) -> String {
    let mut buttons = outgoing.keyboard.iter().flat_map(|keyboard| &keyboard.rows).flatten();
    let found = buttons.find(|button| button.label.contains(label));
    found.unwrap_or_else(|| panic!("manca {label} in {:?}", labels(outgoing))).data.clone()
}

pub(super) fn only(mut sent: Vec<Outgoing>) -> Outgoing {
    assert_eq!(sent.len(), 1, "{sent:?}");
    sent.remove(0)
}

/// Una board con il task "a" che ha fatto una domanda con due risposte suggerite.
pub(super) fn asking() -> Board {
    let mut board = Board::new("ws-1");
    put_task(&mut board, "a", live(WorkerActivity::Running));
    let options = vec!["Rosso".to_string(), "Blu".to_string()];
    let asked = TaskEvent::QuestionAsked { session: "tab-1".into(), text: "Quale colore?".into(), options };
    board.tasks[0].apply(asked, 3).unwrap();
    board
}

/// L'id della domanda di `asking`.
pub(super) fn question_id() -> String {
    asking().tasks[0].questions()[0].id.clone()
}

pub(super) fn with_proposal(title: &str) -> BoardView {
    let mut board = Board::new("ws-1");
    let spec =
        TaskSpec { id: "x".into(), title: title.into(), task: "Fai così\ne cosà".into(), ..TaskSpec::default() };
    board.proposals.push(Proposal {
        id: "p-1".into(),
        source_tab: "tab".into(),
        source_task: None,
        created_at: 1,
        tasks: vec![spec],
    });
    board_view(&board)
}

fn with_settings(patch: &Value) -> BoardView {
    let mut board = Board::new("ws-1");
    board.settings_proposals.push(SettingsProposal {
        id: "s-1".into(),
        source_tab: "tab".into(),
        created_at: 1,
        reason: "Serve per lavorare di notte".into(),
        patch: SettingsPatch::parse(patch).unwrap(),
    });
    board_view(&board)
}

/// La prova di un flusso: banco, ascolto e telefono dell'account collegato.
pub(super) fn with_phone(name: &str, test: impl FnOnce(&mut Phone)) {
    let bench = Bench::new(name);
    bench.link_owner();
    let listening = Listening::new(&bench);
    test(&mut Phone::new(&bench, &listening));
}

/// Apre il dettaglio dell'unica proposta in attesa.
pub(super) fn open_details(phone: &mut Phone) -> Outgoing {
    let notice = only(phone.write("/attesa"));
    only(phone.tap(&button(&notice, "dettaglio")))
}

// --- domande ---

#[test]
fn a_suggested_answer_reaches_the_worker_once() {
    with_phone("answer-option", |phone| {
        phone.bench.app.show("Alfa", board_view(&asking()));
        let question = only(phone.write("/attesa"));
        assert!(text(&question).ends_with("Quale colore?"));
        assert_eq!(labels(&question), ["Rosso", "Blu", "✍️ Scrivi la risposta"]);
        let (red, blue) = (button(&question, "Rosso"), button(&question, "Blu"));

        let reply = only(phone.tap(&red));
        assert_eq!(phone.bench.app.decided(), [format!("answer ws-1/a/{}: Rosso", question_id())]);
        assert_eq!(reply.replaces, Some(1), "l'esito prende il posto della domanda e dei suoi pulsanti");
        assert!(text(&reply).starts_with("✅ Risposta inviata · Alfa") && reply.keyboard.is_none());
        assert_eq!(phone.notices(), [None]);

        phone.assert_gone(&red);
        phone.assert_gone(&blue);
        assert_eq!(phone.log(), [(ActionKind::AnswerQuestion, ActionOutcome::Done)]);
    });
}

#[test]
fn a_free_answer_is_the_next_text_and_keeps_its_lines() {
    with_phone("answer-text", |phone| {
        phone.bench.app.show("Alfa", board_view(&asking()));
        let question = only(phone.write("/attesa"));
        assert!(text(&only(phone.tap(&button(&question, "Scrivi")))).contains("Scrivi qui la risposta"));
        // Un comando, anche sbagliato, resta un comando.
        assert!(text(&only(phone.write("/aiuto"))).starts_with("Cosa puoi"));
        assert!(text(&only(phone.write("/boh"))).starts_with("Non conosco"));
        assert!(phone.bench.app.decided().is_empty());

        assert!(text(&only(phone.write("verde\ncon bordo"))).starts_with("✅ Risposta inviata"));
        assert_eq!(phone.bench.app.decided(), [format!("answer ws-1/a/{}: verde\ncon bordo", question_id())]);
        // La finestra si e' chiusa: un altro testo non va da nessuna parte.
        assert!(text(&only(phone.write("giallo"))).starts_with("Non conosco"));
        assert!(phone.bench.app.decided().is_empty());
    });
}

#[test]
fn an_answer_written_too_late_is_not_delivered() {
    with_phone("answer-late", |phone| {
        phone.bench.app.show("Alfa", board_view(&asking()));
        let question = only(phone.write("/attesa"));
        phone.tap(&button(&question, "Scrivi"));
        phone.bench.clock.advance(MINUTE * 10);
        let update = message_at(50, USER_ID, "verde", NOW_MS / 1000 + 600);
        let reply = only(phone.listening.outgoing(&mut phone.receiver, json!([update])));
        assert!(text(&reply).contains("troppo tempo"));
        assert!(phone.bench.app.decided().is_empty());
    });
}

#[test]
fn a_question_closed_at_the_pc_gets_no_answer() {
    with_phone("answer-closed", |phone| {
        let mut board = asking();
        phone.bench.app.show("Alfa", board_view(&board));
        let question = only(phone.write("/attesa"));
        let answered = TaskEvent::QuestionAnswered { session: "tab-1".into(), question_id: question_id() };
        board.tasks[0].apply(answered, 4).unwrap();
        phone.bench.app.show("Alfa", board_view(&board));
        assert!(text(&only(phone.tap(&button(&question, "Rosso")))).contains("non è più aperta"));
        assert!(phone.bench.app.decided().is_empty());
        assert_eq!(phone.log(), [(ActionKind::AnswerQuestion, ActionOutcome::Outdated)]);
    });
}

#[test]
fn a_worker_that_is_not_waiting_yet_can_be_answered_again() {
    with_phone("answer-again", |phone| {
        phone.bench.app.show("Alfa", board_view(&asking()));
        *phone.bench.app.answer_error.lock().unwrap() = Some(AnswerError::NotWaiting);
        let question = only(phone.write("/attesa"));
        let again = only(phone.tap(&button(&question, "Rosso")));
        assert!(text(&again).contains("Riprova fra poco") && text(&again).ends_with("Quale colore?"));
        *phone.bench.app.answer_error.lock().unwrap() = None;
        phone.tap(&button(&again, "Rosso"));
        assert_eq!(phone.bench.app.decided().len(), 1);
    });
}

#[test]
fn a_text_left_in_the_terminal_is_not_offered_again() {
    with_phone("answer-stuck", |phone| {
        phone.bench.app.show("Alfa", board_view(&asking()));
        *phone.bench.app.answer_error.lock().unwrap() = Some(AnswerError::NotSubmitted);
        let question = only(phone.write("/attesa"));
        let reply = only(phone.tap(&button(&question, "Rosso")));
        assert!(text(&reply).contains("controllalo dal PC") && reply.keyboard.is_none());
        assert_eq!(phone.log(), [(ActionKind::AnswerQuestion, ActionOutcome::Refused)]);
    });
}

// --- proposte ---

#[test]
fn a_proposal_is_read_and_then_accepted_put_on_standby_or_discarded() {
    for (label, decision, kind, outcome) in [
        ("✅ Accetta", "accept=true standby=false", ActionKind::AcceptProposal, "accettata"),
        ("stand-by", "accept=true standby=true", ActionKind::AcceptProposalStandby, "stand-by"),
        ("Scarta", "accept=false standby=false", ActionKind::DiscardProposal, "scartata"),
    ] {
        with_phone(&format!("proposal-{kind:?}"), |phone| {
            phone.bench.app.show("Alfa", with_proposal("Uno"));
            let details = open_details(phone);
            assert!(text(&details).contains("• Uno\nFai così\ne cosà"), "{}", text(&details));
            assert_eq!(details.replaces, None);
            let reply = only(phone.tap(&button(&details, label)));
            assert_eq!(phone.bench.app.decided(), [format!("proposal ws-1/p-1 {decision}")]);
            assert!(text(&reply).contains(outcome), "{}", text(&reply));
            assert_eq!(phone.log(), [(kind, ActionOutcome::Done)]);
            phone.assert_gone(&button(&details, "Scarta"));
        });
    }
}

#[test]
fn a_proposal_decided_in_the_app_meanwhile_is_left_alone() {
    with_phone("proposal-decided", |phone| {
        phone.bench.app.show("Alfa", with_proposal("Uno"));
        let details = open_details(phone);
        phone.bench.app.show("Alfa", board_view(&Board::new("ws-1")));
        assert!(text(&only(phone.tap(&button(&details, "✅ Accetta")))).contains("già stata decisa altrove"));
        assert!(phone.bench.app.decided().is_empty());
        assert_eq!(phone.log(), [(ActionKind::AcceptProposal, ActionOutcome::Outdated)]);
    });
}

#[test]
fn a_proposal_rewritten_meanwhile_is_shown_again_instead_of_accepted() {
    with_phone("proposal-rewritten", |phone| {
        phone.bench.app.show("Alfa", with_proposal("Uno"));
        let details = open_details(phone);
        phone.bench.app.show("Alfa", with_proposal("Due"));
        let again = only(phone.tap(&button(&details, "✅ Accetta")));
        assert!(text(&again).contains("È cambiata") && text(&again).contains("• Due"));
        assert!(phone.bench.app.decided().is_empty());
        phone.tap(&button(&again, "✅ Accetta"));
        assert_eq!(phone.bench.app.decided().len(), 1);
    });
}

#[test]
fn settings_that_touch_permissions_rules_or_commands_can_only_be_discarded() {
    let sensitive = [
        json!({ "worker_permission": "bypass" }),
        json!({ "worker_rules": "Regole nuove" }),
        json!({ "worker_agents": { "claude-code": { "allow": ["Bash(git *)"] } } }),
        json!({ "repos": { ".": { "setup": ["npm ci"] } } }),
        json!({ "launches": [] }),
    ];
    for (index, patch) in sensitive.iter().enumerate() {
        with_phone(&format!("settings-sensitive-{index}"), |phone| {
            phone.bench.app.show("Alfa", with_settings(patch));
            let details = open_details(phone);
            assert_eq!(labels(&details), ["🗑 Scarta"], "{patch}");
            assert!(text(&details).contains("Per approvarla apri l'app"));
            phone.tap(&button(&details, "Scarta"));
            assert_eq!(phone.bench.app.decided(), ["settings ws-1/s-1 accept=false"]);
        });
    }
}

#[test]
fn harmless_settings_can_be_approved_unless_they_become_sensitive() {
    with_phone("settings-approve", |phone| {
        let harmless = json!({ "use_schedule": true });
        phone.bench.app.show("Alfa", with_settings(&harmless));
        let details = open_details(phone);
        assert!(text(&details).contains("use_schedule: null → true"), "{}", text(&details));
        phone.bench.app.show("Alfa", with_settings(&json!({ "worker_permission": "bypass" })));
        let again = only(phone.tap(&button(&details, "Approva")));
        assert_eq!(labels(&again), ["🗑 Scarta"]);
        assert!(phone.bench.app.decided().is_empty());

        phone.bench.app.show("Alfa", with_settings(&harmless));
        let details = open_details(phone);
        assert!(text(&only(phone.tap(&button(&details, "Approva")))).contains("approvate"));
        assert_eq!(phone.bench.app.decided(), ["settings ws-1/s-1 accept=true"]);
    });
}

#[test]
fn settings_too_long_to_read_cannot_be_approved() {
    with_phone("settings-long", |phone| {
        let files: Vec<String> = (0..40).map(|n| format!("cartella-{n}/file.env")).collect();
        phone.bench.app.show("Alfa", with_settings(&json!({ "repos": { ".": { "copy_ignored": files } } })));
        let details = open_details(phone);
        assert_eq!(labels(&details), ["🗑 Scarta"]);
        assert!(text(&details).contains("non stanno tutte"));
    });
}

// --- task e code ---

fn one_task(state: TaskState) -> BoardView {
    let mut board = Board::new("ws-1");
    put_task(&mut board, "a", state);
    board_view(&board)
}

#[test]
fn a_failed_task_is_retried_from_the_queue() {
    with_phone("retry", |phone| {
        phone.bench.app.show("Alfa", one_task(failed(1, FailReason::WorkerFailed)));
        let queue = only(phone.write("/coda"));
        let retry = button(&queue, "🔁 Riprova: Titolo a");
        let reply = only(phone.tap(&retry));
        assert!(text(&reply).starts_with("🔁 Task rimesso in coda · Alfa"));
        assert_eq!(reply.replaces, None, "l'elenco resta, con i suoi altri pulsanti");
        assert_eq!(phone.bench.app.decided(), ["Retry ws-1/a"]);
        phone.assert_gone(&retry);
    });
}

#[test]
fn stopping_a_task_asks_first() {
    with_phone("stop", |phone| {
        phone.bench.app.show("Alfa", one_task(live(WorkerActivity::Running)));
        let ask = |phone: &mut Phone| {
            let queue = only(phone.write("/coda"));
            let confirm = only(phone.tap(&button(&queue, "⏹ Ferma: Titolo a")));
            assert!(phone.bench.app.decided().is_empty(), "serve la conferma");
            confirm
        };
        let confirm = ask(phone);
        assert_eq!(labels(&confirm), ["⏹ Sì, ferma", "Annulla"]);
        assert!(text(&only(phone.tap(&button(&confirm, "Annulla")))).contains("continua"));
        phone.assert_gone(&button(&confirm, "Sì, ferma"));

        let confirm = ask(phone);
        assert!(text(&only(phone.tap(&button(&confirm, "Sì, ferma")))).contains("Task fermato"));
        assert_eq!(phone.bench.app.decided(), ["Stop ws-1/a"]);
        assert_eq!(phone.log(), [(ActionKind::StopTask, ActionOutcome::Done)]);

        // Una conferma dimenticata non vale piu'.
        let confirm = ask(phone);
        phone.bench.clock.advance(MINUTE * 2);
        phone.assert_gone(&button(&confirm, "Sì, ferma"));
    });
}

#[test]
fn a_task_that_changed_meanwhile_is_left_alone() {
    with_phone("task-changed", |phone| {
        phone.bench.app.show("Alfa", one_task(live(WorkerActivity::Running)));
        let queue = only(phone.write("/coda"));
        let confirm = only(phone.tap(&button(&queue, "⏹ Ferma")));
        phone.bench.app.show("Alfa", one_task(TaskState::of(TaskStatus::Done)));
        assert!(text(&only(phone.tap(&button(&confirm, "Sì, ferma")))).contains("adesso è finito"));

        phone.bench.app.show("Alfa", one_task(failed(1, FailReason::WorkerFailed)));
        let queue = only(phone.write("/coda"));
        phone.bench.app.show("Alfa", board_view(&Board::new("ws-1")));
        assert!(text(&only(phone.tap(&button(&queue, "Riprova")))).contains("non c'è più"));
        assert!(phone.bench.app.decided().is_empty());
    });
}

#[test]
fn a_queue_is_paused_and_resumed() {
    with_phone("pause", |phone| {
        let mut view = one_task(TaskState::default());
        phone.bench.app.show("Alfa", view.clone());
        let queue = only(phone.write("/coda"));
        assert!(text(&only(phone.tap(&button(&queue, "Metti in pausa: Alfa")))).starts_with("⏸ Coda in pausa"));
        let queue = only(phone.write("/coda"));
        view.paused = true;
        phone.bench.app.show("Alfa", view);
        // Nel frattempo l'ha messa in pausa qualcun altro.
        assert!(text(&only(phone.tap(&button(&queue, "Metti in pausa")))).contains("già in pausa"));
        let queue = only(phone.write("/coda"));
        assert!(text(&only(phone.tap(&button(&queue, "Riprendi la coda: Alfa")))).starts_with("▶️ Coda ripresa"));
        assert_eq!(phone.bench.app.decided(), ["pause ws-1 true", "pause ws-1 false"]);
    });
}

#[test]
fn nothing_can_be_deleted() {
    with_phone("no-delete", |phone| {
        let mut board = Board::new("ws-1");
        put_task(&mut board, "a", failed(1, FailReason::WorkerFailed));
        put_task(&mut board, "b", TaskState::default());
        put_task(&mut board, "c", TaskState::of(TaskStatus::Done));
        phone.bench.app.show("Alfa", board_view(&board));
        assert_eq!(labels(&only(phone.write("/coda"))), ["⏸ Metti in pausa: Alfa", "🔁 Riprova: Titolo a"]);
    });
}

// --- sicurezza ---

#[test]
fn a_stranger_cannot_use_a_button_even_knowing_its_reference() {
    with_phone("stranger-tap", |phone| {
        phone.bench.app.show("Alfa", one_task(failed(1, FailReason::WorkerFailed)));
        let retry = button(&only(phone.write("/coda")), "Riprova");
        assert!(phone.tap_as(STRANGER_ID, &retry).is_empty());
        assert!(phone.notices().is_empty() && phone.bench.app.decided().is_empty());
        phone.tap(&retry);
        assert_eq!(phone.bench.app.decided().len(), 1, "il pulsante non e' stato consumato");
    });
}

#[test]
fn old_buttons_do_nothing_after_they_expire_or_the_app_restarts() {
    let bench = Bench::new("old-buttons");
    bench.link_owner();
    bench.app.show("Alfa", one_task(failed(1, FailReason::WorkerFailed)));
    let first = Listening::new(&bench);
    let mut phone = Phone::new(&bench, &first);
    let retry = button(&only(phone.write("/coda")), "Riprova");

    let restarted = Listening::new(&bench);
    Phone::new(&bench, &restarted).assert_gone(&retry);

    bench.clock.advance(MINUTE * 60);
    phone.assert_gone(&retry);
}

#[test]
fn a_refusal_of_the_app_is_told_without_its_details() {
    with_phone("refusal", |phone| {
        phone.bench.app.show("Alfa", one_task(failed(1, FailReason::WorkerFailed)));
        *phone.bench.app.refusal.lock().unwrap() = Some(r"C:\progetti\segreto non disponibile".into());
        let queue = only(phone.write("/coda"));
        let reply = only(phone.tap(&button(&queue, "Riprova")));
        assert!(text(&reply).contains("non ha potuto") && !text(&reply).contains("segreto"));
        assert_eq!(phone.log(), [(ActionKind::RetryTask, ActionOutcome::Refused)]);
    });
}

#[test]
fn the_action_log_holds_no_contents() {
    with_phone("log-contents", |phone| {
        phone.bench.app.show("Alfa", board_view(&asking()));
        let question = only(phone.write("/attesa"));
        phone.tap(&button(&question, "Scrivi"));
        phone.write("risposta riservata");
        let file = std::fs::read_to_string(phone.bench.dir.path().join("telegram-actions.json")).unwrap();
        assert!(file.contains("answer_question") && file.contains(&NOW_MS.to_string()));
        for hidden in ["riservata", "Titolo", "Alfa", "colore", "ws-1", "tab-1"] {
            assert!(!file.contains(hidden), "{hidden} in {file}");
        }
    });
}

#[test]
fn the_alerts_carry_the_choices_for_what_they_announce() {
    let bench = Bench::new("alert-buttons");
    bench.link_owner();
    let service = bench.service();
    service.start_saved();
    let sending = bench.transport(1);
    service.board_changed("Alfa", &board_view(&asking()));
    service.board_changed("Alfa", &one_task(failed(1, FailReason::WorkerFailed)));
    service.board_changed("Alfa", &with_proposal("Uno"));
    service.project_proposed("Alfa", "motivo");
    sending.wait_for("sendMessage", 4);
    let first_label = |sent: &Value| sent["reply_markup"]["inline_keyboard"][0][0]["text"].as_str().map(str::to_string);
    let labels: Vec<Option<String>> = sending.calls("sendMessage").iter().map(first_label).collect();
    let expected = [Some("Rosso"), Some("🔁 Riprova"), Some("🔎 Vedi il dettaglio"), None];
    assert_eq!(labels, expected.map(|label| label.map(str::to_string)));
    service.close();
}
