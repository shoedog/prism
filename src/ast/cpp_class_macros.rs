//! A macro between `class` or `struct` and the name of the class (#529).
//!
//! `struct LEVELDB_EXPORT Options {` is a function `Options` to the grammar, one without a parameter
//! list, since it takes `struct LEVELDB_EXPORT` for a type. The parser gets the text with the macro
//! blanked, byte for byte, so that the tree has a class with its members, bases and constructors at
//! the places where the file has them. `ParsedFile::source` keeps the text as written.

use crate::languages::Language;
use std::borrow::Cow;

/// What the compiler itself reads between the keyword and the name. The grammars know it.
const NO_MACRO: &[&str] = &["__attribute__", "__declspec", "alignas", "_Alignas"];
/// What can stand before the name in the declaration of a constructor or destructor.
const SPECIFIERS: &[&str] = &["explicit", "constexpr", "inline", "virtual"];

/// The text for the parser.
pub(super) fn without_class_macros(source: &str, language: Language) -> Cow<'_, str> {
    // Read as C, `class X {` is a function in any case, so its macro does no harm there.
    let keywords: &[&str] = match language {
        Language::C => &["struct", "union"],
        Language::Cpp => &["struct", "union", "class"],
        _ => return Cow::Borrowed(source),
    };
    let text = source.as_bytes();
    // Nearly no file has the shape, so the text is read from its start for a file that has.
    if !keywords.iter().any(|keyword| {
        source
            .match_indices(keyword)
            .any(|(at, _)| header(text, at, keyword).is_some())
    }) {
        return Cow::Borrowed(source);
    }
    let mut out = text.to_vec();
    let mut at = 0;
    while at < text.len() {
        if let Some(next) = skipped(text, at) {
            at = next;
            continue;
        }
        let end = word(text, at);
        let keyword = keywords.iter().find(|k| k.as_bytes() == &text[at..end]);
        if let Some(header) = keyword.and_then(|keyword| header(text, at, keyword)) {
            if is_class_body(text, &text[header.name.0..header.name.1], header.body) {
                for byte in &mut out[header.macros.0..header.macros.1] {
                    if !byte.is_ascii_whitespace() {
                        *byte = b' ';
                    }
                }
            }
        }
        at = end.max(at + 1);
    }
    String::from_utf8(out).map_or(Cow::Borrowed(source), Cow::Owned)
}

struct Header {
    /// From the first macro to the name.
    macros: (usize, usize),
    name: (usize, usize),
    /// The byte after `{`.
    body: usize,
}

/// The header of a class at `at`, if a macro stands before the name.
fn header(text: &[u8], at: usize, keyword: &str) -> Option<Header> {
    if at > 0 && is_word(text[at - 1]) {
        return None;
    }
    let mut next = at + keyword.len();
    if text.get(next).copied().is_some_and(is_word) {
        return None;
    }
    let mut words: Vec<(usize, usize)> = Vec::new();
    loop {
        next = blank(text, next);
        let end = word(text, next);
        if end == next {
            break;
        }
        words.push((next, end));
        next = blank(text, end);
        // The arguments of a macro. `struct X f(..) {` is a function.
        if words.len() == 1 && text.get(next) == Some(&b'(') {
            next = closed(text, next)?;
        }
    }
    let is = |at: &(usize, usize), word: &str| &text[at.0..at.1] == word.as_bytes();
    if words.last().is_some_and(|last| is(last, "final")) {
        words.pop();
    }
    let (name, macros) = words.split_last()?;
    let first = macros.first()?;
    // Macros are written without small letters. `struct result compute ARGUMENTS {` is a function.
    if text[name.0].is_ascii_digit()
        || !macros.iter().all(|&(a, b)| is_macro(&text[a..b]))
        || macros.iter().any(|m| NO_MACRO.iter().any(|n| is(m, n)))
    {
        return None;
    }
    // The rest of the name (`<..>`, `::X`) and the bases.
    let body = next
        + text[next..]
            .iter()
            .position(|b| matches!(b, b'{' | b';' | b'(' | b')' | b'=' | b'}' | b'"' | b'#'))?;
    let rest = &text[next..body];
    (text[body] == b'{' && matches!(rest.first(), None | Some(b':' | b'<'))).then_some(Header {
        macros: (first.0, name.0),
        name: *name,
        body: body + 1,
    })
}

fn is_macro(word: &[u8]) -> bool {
    word.iter().any(u8::is_ascii_uppercase) && !word.iter().any(u8::is_ascii_lowercase)
}

/// Whether the braces that open before `at` are the body of the class `class`: a member of its own
/// name is a constructor or destructor, and the declaration ends after them, `};` or `} UNUSED;`.
/// An object `struct SQL query{..};` and a function have no such member. `Name() = default;` alone is
/// no evidence: that constructor has no body anywhere, and `Name()` finds the entry of the class.
fn is_class_body(text: &[u8], class: &[u8], mut at: usize) -> bool {
    let (mut depth, mut constructor) = (0usize, false);
    // The next token begins a member, but for specifiers and macros.
    let mut begins = true;
    while at < text.len() {
        if let Some(next) = skipped(text, at) {
            if unclear(&text[at..next]) {
                return false;
            }
            at = next;
            continue;
        }
        let to = word(text, at);
        if to > at {
            let word = &text[at..to];
            // `R"(..)"` can hold anything.
            if word.ends_with(b"R") && text.get(to) == Some(&b'"') {
                return false;
            }
            if depth == 0 && begins && word == class && text.get(blank(text, to)) == Some(&b'(') {
                constructor |= has_own_body(text, blank(text, to));
            }
            begins &= SPECIFIERS.iter().any(|s| s.as_bytes() == word) || is_macro(word);
            at = to;
            // `0xFF'FF` is one number.
            if word[0].is_ascii_digit() {
                while text.get(at) == Some(&b'\'') && text.get(at + 1).copied().is_some_and(is_word)
                {
                    at = self::word(text, at + 1);
                }
            }
            continue;
        }
        match text[at] {
            b'}' if depth == 0 => {
                let mut end = blank(text, at + 1);
                let last = word(text, end);
                if is_macro(&text[end..last]) {
                    end = blank(text, last);
                }
                return constructor && text.get(end) == Some(&b';');
            }
            b'}' | b')' => {
                depth = depth.saturating_sub(1);
                begins = depth == 0 && text[at] == b'}';
            }
            b'{' | b'(' => depth += 1,
            b';' => begins = true,
            // After `public:`.
            b':' => begins = text.get(at + 1) != Some(&b':') && text[at - 1] != b':',
            b'~' => {}
            byte if byte.is_ascii_whitespace() => {}
            // A line that goes on, `<%`, `%>`, `%:`: another reading of the text.
            b'\\' => return false,
            b'%' if matches!(text.get(at + 1), Some(b'>' | b':')) => return false,
            b'<' if text.get(at + 1) == Some(&b'%') => return false,
            _ => begins = false,
        }
        at += 1;
    }
    false
}

/// The parameter list at `at` is one of a constructor that is neither `= default` nor `= delete`.
fn has_own_body(text: &[u8], at: usize) -> bool {
    let (mut depth, mut next, mut assigned) = (0usize, at, false);
    while next < text.len() {
        if let Some(end) = skipped(text, next) {
            next = end;
            continue;
        }
        match text[next] {
            b'(' => depth += 1,
            b')' if depth == 0 => return false,
            b')' => depth -= 1,
            b'{' | b';' | b':' if depth == 0 => return !assigned,
            b'}' if depth == 0 => return false,
            b'=' => assigned |= depth == 0,
            _ => {}
        }
        next += 1;
    }
    false
}

/// A comment whose line goes on in the next one.
fn unclear(skipped: &[u8]) -> bool {
    let line = skipped.strip_suffix(b"\n").unwrap_or(skipped);
    skipped.starts_with(b"//") && line.strip_suffix(b"\r").unwrap_or(line).ends_with(b"\\")
}

/// The byte after a comment, a literal or a directive that starts at `at`.
fn skipped(text: &[u8], at: usize) -> Option<usize> {
    let rest = &text[at..];
    let to = |end: &[u8]| {
        let found = rest[2..].windows(end.len()).position(|w| w == end);
        found.map_or(text.len(), |n| at + 2 + n + end.len())
    };
    match rest[0] {
        b'/' if rest.starts_with(b"//") => Some(to(b"\n")),
        b'/' if rest.starts_with(b"/*") => Some(to(b"*/")),
        quote @ (b'"' | b'\'') => {
            let mut end = 1;
            while end < rest.len() && rest[end] != quote && rest[end] != b'\n' {
                end += 1 + usize::from(rest[end] == b'\\');
            }
            Some((at + end + 1).min(text.len()))
        }
        b'#' => {
            let mut end = 1;
            while end < rest.len() && (rest[end] != b'\n' || rest[end - 1] == b'\\') {
                end += 1;
            }
            Some(at + end)
        }
        _ => None,
    }
}

/// The byte after the bracket that closes the one at `at`.
fn closed(text: &[u8], at: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (n, byte) in text[at..].iter().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b';' | b'{' | b'}' | b'"' => return None,
            _ => {}
        }
        if depth == 0 {
            return Some(at + n + 1);
        }
    }
    None
}

fn blank(text: &[u8], at: usize) -> usize {
    at + text[at..]
        .iter()
        .take_while(|b| b.is_ascii_whitespace())
        .count()
}

fn word(text: &[u8], at: usize) -> usize {
    at + text[at..].iter().take_while(|b| is_word(**b)).count()
}

fn is_word(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphanumeric()
}

#[cfg(test)]
#[path = "cpp_class_macros_tests.rs"]
mod tests;
