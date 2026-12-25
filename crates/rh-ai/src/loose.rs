//! Reads JSON the way models sometimes write it: with comments, stray commas, single quotes, words like `True`,
//! or cut off half way. Never fails, never panics; what makes no sense becomes `null`.
//!
//! Proper JSON goes through `serde_json`; this is for the rest.

use serde_json::{Map, Number, Value};
use std::{iter::Peekable, str::Chars};

/// Deeper nesting than any sound has.
const MAX_DEPTH: usize = 24;

/// Read one value from the start of `text`. A value that is cut off is returned as far as it goes.
pub(crate) fn read(text: &str) -> Value {
    Loose {
        rest: text.chars().peekable(),
    }
    .value(0)
}

struct Loose<'a> {
    rest: Peekable<Chars<'a>>,
}

impl Loose<'_> {
    /// Skip blanks, commas and comments.
    fn skip(&mut self, also: &str) {
        while let Some(&c) = self.rest.peek() {
            if c.is_whitespace() || also.contains(c) {
                self.rest.next();
            } else if c == '/' || c == '#' {
                self.comment();
            } else {
                break;
            }
        }
    }

    fn comment(&mut self) {
        let first = self.rest.next();
        let block = first == Some('/') && self.rest.peek() == Some(&'*');
        let mut last = ' ';
        for c in self.rest.by_ref() {
            if (block && last == '*' && c == '/') || (!block && c == '\n') {
                break;
            }
            last = c;
        }
    }

    fn value(&mut self, depth: usize) -> Value {
        self.skip("");
        match self.rest.peek() {
            Some('{') if depth < MAX_DEPTH => self.object(depth),
            Some('[') if depth < MAX_DEPTH => self.array(depth),
            Some(&c) if is_quote(c) => Value::String(self.text()),
            Some(_) => self.word(),
            None => Value::Null,
        }
    }

    fn object(&mut self, depth: usize) -> Value {
        self.rest.next();
        let mut out = Map::new();
        loop {
            self.skip(",;");
            let key = match self.rest.peek() {
                None => break,
                Some('}') => {
                    self.rest.next();
                    break;
                }
                // Somebody else's bracket: this object was never closed.
                Some(']') => break,
                Some(&c) if is_quote(c) => self.text(),
                Some(_) => self.bare(":}],"),
            };
            self.skip("");
            if self.rest.peek() != Some(&':') {
                if key.is_empty() {
                    self.rest.next();
                }
                continue;
            }
            self.rest.next();
            self.skip("");
            // Cut off, or nothing written after the colon.
            if matches!(self.rest.peek(), None | Some('}' | ',')) {
                continue;
            }
            let value = self.value(depth + 1);
            out.insert(key, value);
        }
        Value::Object(out)
    }

    fn array(&mut self, depth: usize) -> Value {
        self.rest.next();
        let mut out = Vec::new();
        loop {
            self.skip(",;");
            match self.rest.peek() {
                None | Some('}') => break,
                Some(']') => {
                    self.rest.next();
                    break;
                }
                Some(':') => {
                    self.rest.next();
                }
                Some(_) => out.push(self.value(depth + 1)),
            }
        }
        Value::Array(out)
    }

    fn text(&mut self) -> String {
        let end = match self.rest.next() {
            Some('\u{201c}') => '\u{201d}',
            Some('\u{2018}') => '\u{2019}',
            Some(c) => c,
            None => return String::new(),
        };
        let mut out = String::new();
        while let Some(c) = self.rest.next() {
            match c {
                '\\' => out.extend(self.escape()),
                c if c == end => break,
                c => out.push(c),
            }
        }
        out
    }

    fn escape(&mut self) -> Option<char> {
        Some(match self.rest.next()? {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' | 'f' => ' ',
            'u' => {
                let mut code = 0;
                for _ in 0..4 {
                    code = code * 16 + self.rest.next_if(char::is_ascii_hexdigit)?.to_digit(16)?;
                }
                char::from_u32(code).unwrap_or('\u{fffd}')
            }
            c => c,
        })
    }

    /// Everything up to one of `ends` or a blank line's end.
    fn bare(&mut self, ends: &str) -> String {
        let mut out = String::new();
        while let Some(c) = self.rest.next_if(|c| !ends.contains(*c) && *c != '\n') {
            out.push(c);
        }
        out.trim().to_string()
    }

    fn word(&mut self) -> Value {
        let word = self.bare(",}]:\"");
        if word.is_empty() {
            // Something that belongs nowhere, such as a lone bracket. Step over it, or we would never end.
            self.rest.next();
            return Value::Null;
        }
        match word.to_ascii_lowercase().as_str() {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            "null" | "none" | "nil" | "undefined" | "nan" => Value::Null,
            _ => match word.trim_start_matches('+').parse::<f64>() {
                Ok(v) => Number::from_f64(v).map_or(Value::Null, Value::Number),
                Err(_) => Value::String(word),
            },
        }
    }
}

fn is_quote(c: char) -> bool {
    matches!(c, '"' | '\'' | '`' | '\u{201c}' | '\u{2018}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_what_models_write() {
        for (text, wanted) in [
            (
                r#"{"a": 1, "b": [true, null,],}"#,
                json!({"a": 1.0, "b": [true, null]}),
            ),
            (
                "{a: 'it''s', // comment\n b: +5, /* more */ c: None}",
                json!({"a": "it", "b": 5.0, "c": null}),
            ),
            (
                "{\u{201c}name\u{201d}: \u{201c}Low Tide\u{201d}}",
                json!({"name": "Low Tide"}),
            ),
            (r#"{"a": {"b": [1, 2"#, json!({"a": {"b": [1.0, 2.0]}})),
            (r#"{"a": "cut o"#, json!({"a": "cut o"})),
            (r#"{"a": 1 "b": 2"#, json!({"a": 1.0, "b": 2.0})),
            (r#"{"a": , "b": "\u00e9\n"}"#, json!({"b": "\u{e9}\n"})),
            ("", Value::Null),
        ] {
            assert_eq!(read(text), wanted, "{text}");
        }
    }

    #[test]
    fn never_gets_stuck() {
        for text in [
            "{{{{", "[[[[", "}}}", ":::", "{]", "[}", "{:}", "\"", "'", "\\", "{\"a\"", "/", "/*",
            "{a", "{\u{0}",
        ] {
            read(text);
        }
        read(&"[".repeat(100_000));
        read(&"{\"a\":".repeat(50_000));
    }
}
