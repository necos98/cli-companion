//! Lettura del transcript dal disco, con un tetto: si legge solo la coda.

use super::transcript::parse_history;
use super::transcript_lines::skip_line;
use crate::agents::claude_code::session_usage::resolve_transcript_path;
use crate::chat::ChatItem;
use crate::platform::Target;
use std::fs::File;
use std::io::{BufReader, Seek, SeekFrom};
use std::path::Path;

/// Byte letti dalla coda del file: una sessione lunga non blocca l'apertura della chat.
const MAX_READ_BYTES: u64 = 32 * 1024 * 1024;

/// La storia della sessione con transcript `transcript_path` (path come lo vede
/// l'agente). Errore, in italiano, solo se il file non si puo' raggiungere o leggere.
pub(super) fn read_history(target: &Target, transcript_path: &str) -> Result<Vec<ChatItem>, String> {
    read_tail(&resolve_transcript_path(target, transcript_path)?, MAX_READ_BYTES)
}

/// La storia negli ultimi `max_bytes` del file.
pub(super) fn read_tail(path: &Path, max_bytes: u64) -> Result<Vec<ChatItem>, String> {
    let unreadable = |e: std::io::Error| format!("Transcript non leggibile: {e}");
    let mut file = File::open(path).map_err(unreadable)?;
    let start = file.metadata().map_err(unreadable)?.len().saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start)).map_err(unreadable)?;
    let mut reader = BufReader::new(file);
    if start > 0 {
        // Si e' partiti a meta' di una riga.
        skip_line(&mut reader).map_err(unreadable)?;
    }
    parse_history(reader).map_err(unreadable)
}
