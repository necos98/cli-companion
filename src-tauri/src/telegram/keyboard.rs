//! I pulsanti sotto un messaggio, come li vuole la Bot API.

use serde_json::{json, Value};

/// Un pulsante: cosa si legge e il riferimento opaco che torna indietro al tocco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub label: String,
    pub data: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keyboard {
    pub rows: Vec<Vec<Button>>,
}

impl Keyboard {
    /// Il `reply_markup` del messaggio. Senza righe toglie i pulsanti a un messaggio che li aveva.
    pub fn markup(&self) -> Value {
        let button = |b: &Button| json!({ "text": b.label, "callback_data": b.data });
        let rows: Vec<Vec<Value>> = self.rows.iter().map(|row| row.iter().map(button).collect()).collect();
        json!({ "inline_keyboard": rows })
    }
}
