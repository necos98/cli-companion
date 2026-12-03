//! Limiti applicati dall'hub a tutto cio' che arriva dagli adattatori e dal
//! frontend: una sorgente difettosa non puo' far crescere la memoria o
//! intasare il canale.

const KIB: usize = 1024;

/// Elementi tenuti per tab: oltre, si scartano i piu' vecchi.
pub const MAX_ITEMS: usize = 1000;
/// Byte di ogni campo di testo (messaggi, input e output degli strumenti, avvisi...).
pub const MAX_TEXT_BYTES: usize = 64 * KIB;
/// Byte del diff di un singolo file.
pub const MAX_DIFF_BYTES: usize = 128 * KIB;
/// Diff tenuti per ogni chiamata a uno strumento.
pub const MAX_DIFFS_PER_TOOL: usize = 50;
/// Voci di una lista di cose da fare.
pub const MAX_TODO_ITEMS: usize = 100;
/// Risorse elencate da una richiesta di permesso.
pub const MAX_RESOURCES: usize = 100;
/// Scelte proposte da una domanda.
pub const MAX_CHOICES: usize = 50;
/// Byte dell'id di un elemento.
pub const MAX_ID_BYTES: usize = 128;
/// Tab di cui si ricorda il transcript: oltre, la memoria si svuota (i tab si
/// dimenticano comunque alla chiusura del terminale).
pub const MAX_TRANSCRIPT_HINTS: usize = 512;
/// Byte del path di un transcript ricordato.
pub const MAX_TRANSCRIPT_PATH_BYTES: usize = 4 * KIB;
/// Byte di un messaggio scritto dall'utente nella chat.
pub const MAX_SEND_BYTES: usize = 16 * KIB;
/// Richieste di permesso trattenute insieme da tutte le chat: ognuna tiene
/// occupata una connessione del canale, che ne ha un numero limitato.
pub const MAX_PENDING_PERMISSIONS: usize = 8;
/// Tab di cui si ricorda che mostrano la chat: oltre, la memoria si svuota
/// (i tab si dimenticano comunque alla chiusura del terminale).
pub const MAX_CHAT_VIEWS: usize = 512;
