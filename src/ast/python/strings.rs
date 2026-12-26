//! Decode the text of Python string literals.

use std::borrow::Cow;

pub(crate) fn decode_string(text: &str) -> Option<String> {
    let quote = text.find(['\'', '"'])?;
    let prefix = text[..quote].to_ascii_lowercase();
    if !matches!(prefix.as_str(), "" | "u" | "r") {
        return None;
    }
    let rest = &text[quote..];
    let delimiter = if rest.starts_with("'''") || rest.starts_with("\"\"\"") {
        &rest[..3]
    } else {
        &rest[..1]
    };
    let body = rest.strip_prefix(delimiter)?.strip_suffix(delimiter)?;
    decode_body(body, prefix == "r")
}

pub(crate) fn decode_body(body: &str, raw: bool) -> Option<String> {
    let body = if body.contains('\r') {
        Cow::Owned(body.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(body)
    };
    if raw {
        return Some(body.into_owned());
    }
    let mut chars = body.chars().peekable();
    let mut result = String::new();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            result.push(ch);
            continue;
        }
        let escaped = chars.next()?;
        match escaped {
            '\n' => (),
            '\\' | '\'' | '"' => result.push(escaped),
            'a' => result.push('\x07'),
            'b' => result.push('\x08'),
            'f' => result.push('\x0c'),
            'n' => result.push('\n'),
            'r' => result.push('\r'),
            't' => result.push('\t'),
            'v' => result.push('\x0b'),
            'x' | 'u' | 'U' => {
                let length = match escaped {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let digits: String = chars.by_ref().take(length).collect();
                if digits.len() != length {
                    return None;
                }
                result.push(char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?);
            }
            '0'..='7' => {
                let mut digits = escaped.to_string();
                for _ in 0..2 {
                    if chars.peek().is_some_and(|c| matches!(c, '0'..='7')) {
                        digits.push(chars.next()?);
                    } else {
                        break;
                    }
                }
                result.push(char::from_u32(u32::from_str_radix(&digits, 8).ok()?)?);
            }
            // Unknown escapes survive in Python; named Unicode escapes require
            // a Unicode name database, so they remain unproved.
            'N' => return None,
            other => {
                result.push('\\');
                result.push(other);
            }
        }
    }
    Some(result)
}
