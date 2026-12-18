//! I due thread del collegamento acceso, uno che ascolta e uno che invia, e il modo di
//! fermarli: ogni attesa (rete, pause, coda vuota) si interrompe subito e nessun
//! `curl` resta vivo.

use super::api::BotApi;
use super::link::Link;
use super::outbox::Outbox;
use super::receiver::{Next, Receiver};
use super::sender::{Delivery, Step, SEND_PACE};
use super::status::TelegramHealth;
use super::stop::StopSignal;
use super::token::BotToken;
use super::transport::Transport;
use std::sync::Arc;
use std::thread::{Builder, JoinHandle};

/// Un trasporto per thread: ognuno ha al piu' una chiamata in corso.
pub struct Transports {
    pub listening: Arc<dyn Transport>,
    pub sending: Arc<dyn Transport>,
}

struct Control {
    stop: StopSignal,
    outbox: Arc<Outbox>,
    transports: Transports,
}

impl Control {
    fn stop(&self) {
        self.stop.raise();
        self.outbox.close();
        self.transports.listening.cancel();
        self.transports.sending.cancel();
    }
}

pub struct Session {
    control: Arc<Control>,
    threads: Vec<JoinHandle<()>>,
}

impl Session {
    pub fn start(token: BotToken, transports: Transports, link: &Arc<Link>) -> Result<Self, String> {
        let listening = BotApi::new(token.clone(), transports.listening.clone());
        let sending = BotApi::new(token, transports.sending.clone());
        let control = Arc::new(Control { stop: StopSignal::default(), outbox: Arc::default(), transports });
        link.actions.attach(control.outbox.clone());
        let mut session = Self { control, threads: Vec::new() };
        let started = session
            .spawn("telegram-listen", link, move |control, link| listen(&listening, control, link))
            .and_then(|()| session.spawn("telegram-send", link, move |control, link| send(&sending, control, link)));
        match started {
            Ok(()) => Ok(session),
            Err(error) => {
                session.stop();
                Err(error)
            }
        }
    }

    fn spawn(
        &mut self,
        name: &str,
        link: &Arc<Link>,
        body: impl FnOnce(&Control, &Link) + Send + 'static,
    ) -> Result<(), String> {
        let (control, link) = (self.control.clone(), link.clone());
        let run = move || {
            body(&control, &link);
            // Se uno dei due si ferma (token rifiutato) si ferma anche l'altro.
            control.stop();
        };
        let thread = Builder::new().name(name.to_string()).spawn(run);
        self.threads.push(thread.map_err(|e| format!("impossibile avviare il collegamento con Telegram: {e}"))?);
        Ok(())
    }

    pub fn outbox(&self) -> &Outbox {
        &self.control.outbox
    }

    /// Ferma tutto senza aspettare: basta all'uscita dell'app.
    pub fn cancel(&self) {
        self.control.stop();
    }

    /// Ferma tutto e aspetta la fine dei thread.
    pub fn stop(self) {
        self.cancel();
        for thread in self.threads {
            if thread.join().is_err() {
                log::error!("telegram: un thread del collegamento è terminato in modo anomalo");
            }
        }
    }
}

fn listen(api: &BotApi, control: &Control, link: &Link) {
    let mut receiver = Receiver::new(api, link);
    while let Next::After(pause) = receiver.round() {
        if control.stop.wait(pause) {
            return;
        }
    }
}

fn send(api: &BotApi, control: &Control, link: &Link) {
    while let Some(outgoing) = control.outbox.next() {
        let parts = outgoing.message.parts();
        for (index, part) in parts.iter().enumerate() {
            // Di un messaggio in piu' parti la prima sostituisce e l'ultima porta i pulsanti.
            let is_last = index + 1 == parts.len();
            let mut delivery = Delivery::new(outgoing.chat_id, part)
                .replacing(outgoing.replaces.filter(|_| index == 0))
                .with_keyboard(outgoing.keyboard.as_ref().filter(|_| is_last));
            let step = loop {
                match delivery.attempt(api) {
                    Step::Retry(wait) if control.stop.wait(wait) => return,
                    Step::Retry(_) => {}
                    step => break step,
                }
            };
            match step {
                Step::Delivered => link.set_blocked(false),
                Step::Blocked => link.set_blocked(true),
                Step::TokenRejected => return link.set_health(TelegramHealth::TokenRejected),
                Step::Cancelled => return,
                Step::Refused | Step::Retry(_) => {}
            }
            if let Some(receipt) = outgoing.receipt.as_ref().filter(|_| is_last) {
                link.actions.delivered(receipt, delivery.message_id());
            }
            if control.stop.wait(SEND_PACE) {
                return;
            }
        }
    }
}
