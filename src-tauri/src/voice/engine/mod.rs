//! Il processo che ascolta: lo stesso eseguibile dell'app lanciato con `--voice-engine`.
//! Riceve l'audio su stdin e dice su stdout cosa sente. Sta fuori dall'app perche' le
//! librerie native non possano farla cadere, e perche' a fine conversazione i circa 820 MB
//! del modello tornino tutti al sistema.
//!
//! - `turns`: quando comincia e finisce una frase (puro); `protocol`: i messaggi;
//! - `worker`: ascolta e trascrive, su due thread, sopra due trait;
//! - `native`: i due trait con sherpa-onnx, caricato dai file verificati dall'app.
//!
//! Non apre porte di rete e non scrive nulla su disco. Finisce quando si chiude stdin.

mod native;
pub mod protocol;
pub mod turns;
mod worker;

use std::io;

/// Esce quando l'app chiude stdin. La cartella corrente e' quella dei componenti.
pub fn run(argument: &str) -> Result<(), String> {
    let closing = protocol::parse_argument(argument).ok_or("argomento di --voice-engine non valido")?;
    let (detector, transcriber) = native::load()?;
    worker::run(closing, detector, transcriber, io::stdin().lock(), io::stdout()).map_err(|e| e.to_string())
}
