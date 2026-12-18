//! Le domande degli hook trattenute dall'hub come card: risposta, doppia risposta,
//! scadenza, rilascio. Dall'altra parte c'e' un agente finto.

use super::*;
use crate::agents::testing::FakeIntegration;
use crate::agents::{ChatContext, TerminalInput};
use crate::chat::hub::{ChatHub, ChatOutput};
use crate::chat::limits::MAX_HELD_REQUESTS;
use crate::chat::{question_card_id, QuestionAnswer, QuestionReply, QuestionRequest, QuestionState};
use crate::platform::Target;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Barrier, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const TAB: &str = "tab-1";
const AGENT: &str = "fake";
/// Attesa delle prove che non devono scadere da sole.
const LONG: Duration = Duration::from_secs(30);
/// Tetto di ogni attesa di un effetto in un altro thread.
const DEADLINE: Duration = Duration::from_secs(10);

struct NoTerminal;

impl TerminalInput for NoTerminal {
    fn write(&self, _: &[u8]) -> Result<(), String> {
        Ok(())
    }

    fn write_after(&self, _: Duration, _: Vec<u8>) {}
}

type Card = (String, QuestionState);

/// Una chat aperta: ogni stato delle card di domanda arriva su un canale.
struct Chat {
    hub: Arc<ChatHub>,
    fake: FakeIntegration,
    cards: mpsc::Receiver<Card>,
}

fn ctx() -> ChatContext {
    ChatContext {
        tab_id: TAB.to_string(),
        target: Target::Windows,
        transcript_path: None,
        terminal: Arc::new(NoTerminal),
    }
}

fn chat_with(features: ChatFeatures, visible: bool) -> Chat {
    let (hub, fake) = (Arc::new(ChatHub::default()), FakeIntegration::full(AGENT));
    *fake.chat.features.lock().unwrap() = features;
    let (sender, cards) = mpsc::channel();
    let sender = Mutex::new(sender);
    let output: ChatOutput = Arc::new(move |event| {
        if let ChatEvent::Upsert { item: ChatItem::Question { id, state, .. } } = event {
            // Alla fine della prova nessuno ascolta piu'.
            let _ = sender.lock().unwrap().send((id, state));
        }
    });
    hub.open(&fake, AGENT, ctx(), output).unwrap();
    hub.set_chat_visible(TAB, visible);
    Chat { hub, fake, cards }
}

fn chat(visible: bool) -> Chat {
    chat_with(
        ChatFeatures { permission_reply: true, question_reply: true, interrupt: true, types_in_terminal: true },
        visible,
    )
}

fn request(call: Option<&str>) -> QuestionRequest {
    let plain = QuestionRequest::plain("Quale?".to_string(), vec!["A".to_string(), "B".to_string()]);
    QuestionRequest { call: call.map(str::to_string), ..plain }
}

fn pick(value: &str) -> QuestionReply {
    let answer = QuestionAnswer { key: "0".to_string(), selected: vec![value.to_string()], text: None };
    QuestionReply::Answer { answers: vec![answer] }
}

impl Chat {
    fn ask(&self, call: &str, timeout: Duration, gone: Arc<AtomicBool>) -> JoinHandle<Option<QuestionReply>> {
        let (hub, request) = (Arc::clone(&self.hub), request(Some(call)));
        std::thread::spawn(move || hub.ask_question(TAB, AGENT, &request, timeout, &|| gone.load(Ordering::SeqCst)))
    }

    /// Un hook che chiede: ritorna quando la sua card e' aperta.
    fn held(&self, call: &str) -> JoinHandle<Option<QuestionReply>> {
        let hook = self.ask(call, LONG, Arc::default());
        assert_eq!(self.card(), (question_card_id(call), QuestionState::Open));
        hook
    }

    fn ask_now(&self, agent: &str, request: &QuestionRequest) -> Option<QuestionReply> {
        self.hub.ask_question(TAB, agent, request, LONG, &|| false)
    }

    fn card(&self) -> Card {
        self.cards.recv_timeout(DEADLINE).expect("la card non e' cambiata")
    }

    fn assert_no_card(&self) {
        assert_eq!(self.cards.try_recv().ok(), None);
    }
}

#[test]
fn the_answer_reaches_the_hook_and_stays_on_the_card() {
    let chat = chat(true);
    let hook = chat.held("c1");
    let id = question_card_id("c1");
    assert!(chat.hub.reply_question(TAB, &id, pick("7")).unwrap_err().contains("non prevista"));
    chat.hub.reply_question(TAB, &id, pick("1")).unwrap();
    assert_eq!(hook.join().unwrap(), Some(pick("1")));
    assert_eq!(chat.card(), (id.clone(), QuestionState::Answered { reply: pick("1") }));
    // La sorgente racconta la stessa domanda, piu' tardi e piu' povera: la risposta resta.
    let late = ChatItem::Question { id, request: request(Some("c1")), state: QuestionState::Expired };
    chat.fake.chat.emit(upsert(late));
    chat.assert_no_card();
    assert!(chat.fake.chat.received().is_empty(), "la risposta passa dall'hook, non dalla sessione");
}

#[test]
fn only_the_first_of_two_answers_counts() {
    let chat = chat(true);
    let hook = chat.held("c1");
    let id = question_card_id("c1");
    let start = Arc::new(Barrier::new(2));
    let racers = ["0", "1"].map(|value| {
        let (hub, id, start) = (Arc::clone(&chat.hub), id.clone(), Arc::clone(&start));
        std::thread::spawn(move || {
            start.wait();
            hub.reply_question(TAB, &id, pick(value)).map(|()| pick(value))
        })
    });
    let results = racers.map(|racer| racer.join().unwrap());
    let accepted: Vec<_> = results.iter().flatten().cloned().collect();
    assert_eq!(accepted.len(), 1, "{results:?}");
    assert_eq!(hook.join().unwrap(), Some(accepted[0].clone()));
    assert_eq!(chat.card().1, QuestionState::Answered { reply: accepted[0].clone() });
    assert!(chat.hub.reply_question(TAB, &id, pick("0")).unwrap_err().contains("non è più in attesa"));
    chat.assert_no_card();
}

#[test]
fn without_anyone_looking_the_terminal_asks_at_once() {
    let chat = chat(false);
    let started = Instant::now();
    assert_eq!(chat.ask_now(AGENT, &request(Some("c1"))), None);
    assert_eq!(chat.card(), (question_card_id("c1"), QuestionState::InTerminal));
    assert!(chat.hub.reply_question(TAB, &question_card_id("c1"), pick("0")).is_err());
    // Senza una chiamata nessuno chiuderebbe quella card: non compare.
    assert_eq!(chat.ask_now(AGENT, &request(None)), None);
    assert!(started.elapsed() < DEADLINE);
    chat.assert_no_card();
}

#[test]
fn a_question_that_the_chat_cannot_show_is_not_held() {
    let chat = chat(true);
    assert_eq!(chat.ask_now(AGENT, &QuestionRequest { fields: Vec::new(), ..request(Some("c1")) }), None);
    assert_eq!(chat.ask_now("altro", &request(Some("c1"))), None);
    assert_eq!(chat.hub.ask_question("tab-2", AGENT, &request(Some("c1")), LONG, &|| false), None);
    chat.assert_no_card();
}

#[test]
fn an_agent_that_cannot_answer_questions_is_released_at_once() {
    let features =
        ChatFeatures { permission_reply: true, question_reply: false, interrupt: true, types_in_terminal: true };
    let chat = chat_with(features, true);
    assert_eq!(chat.ask_now(AGENT, &request(Some("c1"))), None);
    chat.assert_no_card();
    assert!(chat.hub.reply_question(TAB, "question:c1", pick("0")).unwrap_err().contains("non permette"));
}

#[test]
fn leaving_the_chat_or_choosing_the_terminal_releases_the_question() {
    let chat = chat(true);
    let id = question_card_id("c1");
    let hook = chat.held("c1");
    chat.hub.question_to_terminal(TAB, &id).unwrap();
    assert_eq!(hook.join().unwrap(), None);
    assert_eq!(chat.card(), (id.clone(), QuestionState::InTerminal));
    assert!(chat.hub.question_to_terminal(TAB, &id).is_err());
    assert!(chat.hub.reply_question(TAB, &id, pick("0")).is_err());
    let hook = chat.held("c2");
    assert!(chat.hub.question_to_terminal("tab-2", &question_card_id("c2")).is_err(), "e' di un altro tab");
    chat.hub.set_chat_visible(TAB, false);
    assert_eq!(hook.join().unwrap(), None);
    assert_eq!(chat.card().1, QuestionState::InTerminal);
}

#[test]
fn a_question_ends_with_its_wait_or_with_its_hook() {
    let chat = chat(true);
    let hook = chat.ask("c1", Duration::from_millis(50), Arc::default());
    assert_eq!(chat.card().1, QuestionState::Open);
    assert_eq!(hook.join().unwrap(), None);
    assert_eq!(chat.card().1, QuestionState::InTerminal, "ora la chiede il terminale");
    let gone = Arc::new(AtomicBool::new(false));
    let hook = chat.ask("c2", LONG, Arc::clone(&gone));
    assert_eq!(chat.card().1, QuestionState::Open);
    gone.store(true, Ordering::SeqCst);
    assert_eq!(hook.join().unwrap(), None);
    assert_eq!(chat.card().1, QuestionState::Expired, "l'agente non aspetta piu'");
}

#[test]
fn a_held_call_is_not_held_twice_and_the_waits_are_limited() {
    let chat = chat(true);
    let mut hooks = vec![chat.held("c0")];
    assert_eq!(chat.ask_now(AGENT, &request(Some("c0"))), None);
    chat.assert_no_card();
    hooks.extend((1..MAX_HELD_REQUESTS).map(|n| chat.held(&format!("c{n}"))));
    assert_eq!(chat.ask_now(AGENT, &request(Some("di troppo"))), None);
    assert_eq!(chat.card(), (question_card_id("di troppo"), QuestionState::InTerminal));
    chat.hub.set_chat_visible(TAB, false);
    assert!(hooks.into_iter().all(|hook| hook.join().unwrap().is_none()));
}

#[test]
fn the_session_answers_the_questions_it_published() {
    let chat = chat(true);
    let card = ChatItem::Question { id: "q".to_string(), request: request(None), state: QuestionState::Open };
    chat.fake.chat.emit(upsert(card));
    chat.hub.reply_question(TAB, "q", pick("0")).unwrap();
    let expected = ChatCommand::ReplyQuestion { id: "q".to_string(), reply: pick("0") };
    assert_eq!(chat.fake.chat.received(), vec![expected]);
}

#[test]
fn a_question_of_the_session_can_also_be_answered_in_the_terminal() {
    let chat = chat(true);
    let card = |state: QuestionState| upsert(ChatItem::Question { id: "q".to_string(), request: request(None), state });
    chat.fake.chat.emit(card(QuestionState::Open));
    // Non c'e' un hook da rilasciare: la scheda resta aperta finche' qualcuno risponde.
    chat.hub.question_to_terminal(TAB, "q").unwrap();
    assert_eq!(chat.card().1, QuestionState::Open);
    chat.fake.chat.emit(card(QuestionState::Expired));
    assert!(chat.hub.question_to_terminal(TAB, "q").is_err());
    assert!(chat.hub.question_to_terminal(TAB, "mai vista").is_err());
}

#[test]
fn a_secret_answer_reaches_the_hook_but_not_the_card() {
    let chat = chat(true);
    let mut secret = request(Some("c1"));
    secret.fields[0].secret = true;
    let hub = Arc::clone(&chat.hub);
    let hook = std::thread::spawn(move || hub.ask_question(TAB, AGENT, &secret, LONG, &|| false));
    let (id, _) = chat.card();
    let reply = |text: Option<&str>| {
        let answer = QuestionAnswer { key: "0".into(), selected: Vec::new(), text: text.map(str::to_string) };
        QuestionReply::Answer { answers: vec![answer] }
    };
    chat.hub.reply_question(TAB, &id, reply(Some("hunter2"))).unwrap();
    assert_eq!(hook.join().unwrap(), Some(reply(Some("hunter2"))));
    assert_eq!(chat.card().1, QuestionState::Answered { reply: reply(None) });
}
