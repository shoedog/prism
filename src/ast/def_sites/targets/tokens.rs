//! S7 needs spelling order and multiplicity, including anonymous tokens.
//! Offsets into normalized text never leave this module.
use super::*;
use crate::call_graph::c::macro_census as lex;

const INVALID: &str = "statement-lexical";

#[derive(Clone, Copy)]
pub(super) enum Token<'a> {
    Word(&'a str),
    Punct(u8),
    Literal,
}

pub(super) fn normalized(src: &str) -> Proof<String> {
    // Distinct phase results are themselves uncertainty. Do not concatenate
    // streams or let one variant's delimiter close another's group.
    let norms = lex::distinct_norms(src);
    let [norm] = norms.as_slice() else {
        return Err(INVALID);
    };
    lex::strip_piece(src, *norm, true, true).ok_or(INVALID)
}

fn quoted(b: &[u8], q: usize) -> Proof<usize> {
    let mut i = q + 1;
    while i < b.len() {
        match b[i] {
            c if c == b[q] => return Ok(i + 1),
            b'\n' => break,
            b'\\' => i += 1,
            _ => (),
        }
        i += 1;
    }
    Err(INVALID)
}

// The census gives the maximal pp-number. Only accept standard suffixes:
// an identifier joined to the literal could be a user-defined suffix.
fn number(s: &str) -> bool {
    let hex = s.starts_with("0x") || s.starts_with("0X");
    let binary = s.starts_with("0b") || s.starts_with("0B");
    let digits = if hex || binary { &s[2..] } else { s };
    let digit = |c: char| c.is_ascii_digit() || (hex && c.is_ascii_hexdigit());
    let rest = digits.trim_start_matches(|c| digit(c) || c == '\'');
    let fraction = rest.starts_with('.');
    let rest = rest
        .strip_prefix('.')
        .map_or(rest, |v| v.trim_start_matches(|c| digit(c) || c == '\''));
    let exponent = if hex {
        rest.starts_with(['p', 'P'])
    } else {
        rest.starts_with(['e', 'E'])
    };
    if fraction || exponent {
        if binary || (hex && !exponent) {
            return false;
        }
        let suffix = if exponent {
            let body = rest[1..].strip_prefix(['+', '-']).unwrap_or(&rest[1..]);
            if !body.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                return false;
            }
            body.trim_start_matches(|c: char| c.is_ascii_digit() || c == '\'')
        } else {
            rest
        };
        matches!(suffix, "" | "f" | "F" | "l" | "L")
    } else {
        !digits.is_empty()
            && matches!(
                rest.to_ascii_lowercase().as_str(),
                "" | "u" | "l" | "ll" | "ul" | "lu" | "ull" | "llu"
            )
    }
}

pub(super) fn scan<'a>(text: &'a str, mut visit: impl FnMut(Token<'a>) -> Proof<()>) -> Proof<()> {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() && c != b'\n' {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
            let end = lex::lex_number_end(b, i, true);
            if !number(&text[i..end]) {
                return Err(INVALID);
            }
            i = end;
            visit(Token::Literal)?;
            continue;
        }
        let q = lex::lex_ident_end(b, i).unwrap_or(i);
        let word = &text[i..q];
        if !word.is_ascii() || word.contains(['\\', '$']) {
            return Err(INVALID);
        }
        if matches!(b.get(q), Some(b'"' | b'\'')) {
            i = if lex::lex_is_raw_prefix(word) && b[q] == b'"' {
                lex::lex_raw_string_end(b, q).ok_or(INVALID)?
            } else if matches!(word, "" | "u8" | "u" | "U" | "L") {
                quoted(b, q)?
            } else {
                return Err(INVALID);
            };
            if i < b.len() && lex::lex_ident_end(b, i).is_some() {
                return Err(INVALID);
            }
            visit(Token::Literal)?;
        } else if c == b'%' && b.get(i + 1) == Some(&b':') {
            visit(Token::Punct(b'#'))?;
            i += 2;
        } else if q != i {
            visit(Token::Word(word))?;
            i = q;
        } else {
            if !b"\n{}[]();:?.~!+-*/%&|^=<>#, ".contains(&c) {
                return Err(INVALID);
            }
            visit(Token::Punct(c))?;
            i += 1;
        }
    }
    Ok(())
}

pub(in crate::ast::def_sites) fn unique(src: &str) -> Proof<()> {
    if src.len() > 65536 {
        return Err("statement-budget");
    }
    let text = normalized(src)?;
    let mut names = BTreeSet::new();
    let mut count = 0;
    scan(&text, |token| {
        count += 1;
        if count > 8192 {
            return Err("statement-budget");
        }
        if let Token::Word(word) = token {
            if !builtin_declarators::CPP_KEYWORDS
                .split_ascii_whitespace()
                .any(|kw| kw == word)
                && !names.insert(word)
            {
                return Err("repeated-name");
            }
        }
        Ok(())
    })
}
