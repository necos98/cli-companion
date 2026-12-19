//! Chi riconosce la voce e chi la trascrive, dove esistono: `sherpa` su Windows a 64 bit.

use super::worker::{Detector, Transcriber};

#[cfg(all(windows, target_arch = "x86_64"))]
#[path = "sherpa.rs"]
mod sherpa;

#[cfg(all(windows, target_arch = "x86_64"))]
pub fn load() -> Result<(impl Detector, impl Transcriber), String> {
    sherpa::load()
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub fn load() -> Result<(Never, Never), String> {
    Err("il motore di ascolto esiste solo per Windows".to_string())
}

/// Non si costruisce mai.
#[cfg(not(all(windows, target_arch = "x86_64")))]
pub enum Never {}

#[cfg(not(all(windows, target_arch = "x86_64")))]
impl Detector for Never {
    fn has_voice(&mut self, _: &[f32]) -> bool {
        match *self {}
    }

    fn reset(&mut self) {
        match *self {}
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
impl Transcriber for Never {
    fn transcribe(&mut self, _: &[f32]) -> String {
        match *self {}
    }
}
