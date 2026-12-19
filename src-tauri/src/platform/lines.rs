//! Lettura di un flusso a righe senza fidarsi della loro lunghezza.

use std::io::{self, BufRead};

/// Una riga letta.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Text(String),
    /// Piu' lunga del tetto: scartata per intero.
    TooLong,
}

/// Legge fino a LF (un CR finale si toglie). Oltre `max` byte la riga si
/// scarta senza tenerla in memoria. `Ok(None)` = fine del flusso.
pub(crate) fn read_line(reader: &mut impl BufRead, max: usize) -> io::Result<Option<Line>> {
    let mut buf = Vec::new();
    let mut too_long = false;
    let mut seen = false;
    loop {
        let (used, ended) = {
            let available = match reader.fill_buf() {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            if available.is_empty() {
                break;
            }
            seen = true;
            let end = available.iter().position(|b| *b == b'\n');
            let chunk = &available[..end.unwrap_or(available.len())];
            if !too_long {
                if buf.len() + chunk.len() > max {
                    too_long = true;
                    buf = Vec::new();
                } else {
                    buf.extend_from_slice(chunk);
                }
            }
            (end.map_or(chunk.len(), |at| at + 1), end.is_some())
        };
        reader.consume(used);
        if ended {
            break;
        }
    }
    if !seen {
        return Ok(None);
    }
    if too_long {
        return Ok(Some(Line::TooLong));
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    Ok(Some(Line::Text(String::from_utf8_lossy(&buf).into_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Cursor};

    fn lines(input: &str, max: usize) -> Vec<Line> {
        // Buffer minuscolo: le righe attraversano piu' riempimenti.
        let mut reader = BufReader::with_capacity(3, Cursor::new(input.as_bytes().to_vec()));
        std::iter::from_fn(|| read_line(&mut reader, max).unwrap()).collect()
    }

    fn text(s: &str) -> Line {
        Line::Text(s.to_string())
    }

    #[test]
    fn lines_split_only_on_lf_and_lose_a_trailing_cr() {
        let input = "{\"a\":\"x\u{2028}y\u{2029}z\"}\n{\"b\":1}\r\nultima senza fine";
        assert_eq!(
            lines(input, 1024),
            [text("{\"a\":\"x\u{2028}y\u{2029}z\"}"), text("{\"b\":1}"), text("ultima senza fine")]
        );
        assert!(lines("", 1024).is_empty());
        assert_eq!(lines("\n\n", 1024), [text(""), text("")]);
    }

    #[test]
    fn a_line_over_the_limit_is_dropped_whole_and_the_next_one_survives() {
        let input = format!("{}\ncorta\n{}", "x".repeat(50), "y".repeat(50));
        assert_eq!(lines(&input, 10), [Line::TooLong, text("corta"), Line::TooLong]);
        assert_eq!(lines("0123456789\n", 10), [text("0123456789")]);
    }

    #[test]
    fn invalid_utf8_does_not_break_the_reader() {
        let mut reader = BufReader::new(Cursor::new(vec![b'a', 0xff, b'b', b'\n']));
        assert_eq!(read_line(&mut reader, 100).unwrap(), Some(text("a\u{fffd}b")));
    }
}
