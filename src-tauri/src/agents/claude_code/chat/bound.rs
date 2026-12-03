//! Tagli di testo su un confine di carattere, per i campi dei frame.

use crate::chat::cut;

/// Il testo tagliato a `max` byte, e `true` se ha tagliato.
pub(super) fn bounded_flag(text: &str, max: usize) -> (String, bool) {
    let mut owned = text.to_string();
    let was_cut = cut(&mut owned, max);
    (owned, was_cut)
}

/// Il testo tagliato a `max` byte.
pub(super) fn bounded(text: &str, max: usize) -> String {
    bounded_flag(text, max).0
}
