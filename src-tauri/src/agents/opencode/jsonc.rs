//! JSON con commenti e virgole finali (`opencode.jsonc`) -> JSON.

/// Toglie i commenti (`//`, `/* */`) e le virgole prima di `}` o `]`; le stringhe restano intatte.
pub(super) fn to_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    // Dove sta una virgola che potrebbe essere l'ultima.
    let mut comma: Option<usize> = None;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                comma = None;
                out.push(c);
                while let Some(c) = chars.next() {
                    out.push(c);
                    match c {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '/' if chars.peek() == Some(&'/') => while chars.next_if(|c| *c != '\n').is_some() {},
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut previous = ' ';
                for c in chars.by_ref() {
                    if previous == '*' && c == '/' {
                        break;
                    }
                    previous = c;
                }
            }
            _ => {
                if let (']' | '}', Some(at)) = (c, comma) {
                    out.remove(at);
                }
                if c == ',' {
                    comma = Some(out.len());
                } else if !c.is_whitespace() {
                    comma = None;
                }
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn comments_and_trailing_commas_go_and_strings_stay() {
        let text =
            "\u{feff}{\n  // riga\n  \"url\": \"http://a//b\", /* blocco,\n */\n  \"text\": \"a \\\" , } // no\",\n  \
                    \"list\": [1, 2, /* fine */ ],\n}\n// coda";
        let value: Value = serde_json::from_str(&to_json(text)).unwrap();
        assert_eq!(value, json!({ "url": "http://a//b", "text": "a \" , } // no", "list": [1, 2] }));
    }

    #[test]
    fn plain_json_and_broken_text_pass_unchanged() {
        for text in [r#"{"a":[1,"x,]"]}"#, "", "{", "\"aperta"] {
            assert_eq!(to_json(text), text);
        }
    }
}
