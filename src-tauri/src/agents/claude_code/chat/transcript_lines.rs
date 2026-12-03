//! Lettura per righe con un tetto: una riga enorme si salta senza caricarla.

use std::io::{self, BufRead, Read};

/// Salta il resto della riga corrente (fino al prossimo `\n`, compreso).
pub(super) fn skip_line(reader: &mut impl BufRead) -> io::Result<()> {
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            return Ok(());
        }
        match buf.iter().position(|byte| *byte == b'\n') {
            Some(end) => {
                reader.consume(end + 1);
                return Ok(());
            }
            None => {
                let len = buf.len();
                reader.consume(len);
            }
        }
    }
}

/// Chiama `f` con ogni riga (senza fine riga) lunga al piu' `max_bytes` e UTF-8
/// valida; le altre si saltano. L'ultima riga puo' mancare del `\n`.
pub(super) fn for_each_line(mut reader: impl BufRead, max_bytes: usize, mut f: impl FnMut(&str)) -> io::Result<()> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let read = (&mut reader).take(max_bytes as u64 + 1).read_until(b'\n', &mut buf)?;
        if read == 0 {
            return Ok(());
        }
        if buf.last() != Some(&b'\n') && buf.len() > max_bytes {
            skip_line(&mut reader)?;
            continue;
        }
        if let Ok(line) = std::str::from_utf8(&buf) {
            f(line.trim_end());
        }
    }
}
