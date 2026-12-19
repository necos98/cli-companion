//! Testi in ingresso: lunghezza e ritaglio di stringhe, indipendenti dal dominio.

/// Testo obbligatorio: trim, 1..=`max` caratteri.
pub fn req_text(label: &str, s: &str, max: usize) -> Result<String, String> {
    let t = s.trim();
    if t.is_empty() {
        return Err(format!("{label} is missing"));
    }
    if t.chars().count() > max {
        return Err(format!("{label} is too long (max {max} characters)"));
    }
    Ok(t.to_string())
}

/// I caratteri che cambiano il verso di lettura: farebbero leggere un testo diverso
/// da quello che c'e'.
pub fn reorders_text(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Un carattere che non si vede, o che fa leggere un testo diverso da quello vero.
pub fn is_deceptive(c: char) -> bool {
    reorders_text(c)
        || c.is_control()
        || matches!(
            c,
            '\u{00AD}' | '\u{034F}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}'
                | '\u{200B}'..='\u{200D}' | '\u{2028}' | '\u{2029}' | '\u{2060}'..='\u{2065}' | '\u{206A}'..='\u{206F}'
                | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFB}'
                | '\u{E0000}'..='\u{E0FFF}'
        )
}

/// `s` come si legge: righe separate da `\n`, spazi al posto dei tab, e nessun carattere che non si
/// vede o che inganna.
pub fn visible_text(s: &str) -> String {
    s.replace("\r\n", "\n")
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| *c == '\n' || !is_deceptive(*c))
        .collect()
}

/// Primi `max` caratteri di `s` (mai in mezzo a un carattere).
pub fn clip_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// Primi `max` caratteri di `s` (mai in mezzo a un carattere), con "…" se tagliato.
pub fn clip_with_ellipsis(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}
