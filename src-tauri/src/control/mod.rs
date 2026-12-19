//! Comandare l'app da fuori dalle sue pagine: cio' che Telegram e l'assistente fanno
//! sulle code e sulle sessioni aperte. Sono le stesse funzioni dell'interfaccia, con le
//! stesse validazioni; qui stanno anche i controlli che precedono ogni azione, perche'
//! chi comanda da fuori non vede com'e' adesso cio' su cui agisce.
//!
//! - `port`: cosa si puo' chiedere all'app (`AppControl`); `app`: l'app vera;
//! - `lookup`: ritrovare una sessione, una domanda, una proposta com'e' adesso;
//! - `deliver`: scrivere a una sessione solo se puo' ricevere un testo.

mod app;
mod deliver;
mod lookup;
mod port;
#[cfg(test)]
pub mod testing;

pub use app::TauriControl;
pub use deliver::{deliver, readiness, NotSent};
pub use lookup::{find_proposal, find_question, find_session, fingerprint};
pub use port::{AppControl, RemoteSession, WorkspaceBoard};
