//! S1m checks the existing preprocessor token stream before unioning parameter sets.
use super::{parse_define, tokenize_seq_lex, Lex, MacroFacts, Tok};
use std::collections::BTreeSet;

pub(super) fn operator(token: &[u8]) -> bool {
    matches!(token, b"+" | b"-" | b"*" | b"/" | b"%")
        || matches!(token, b"<" | b">" | b"<=" | b">=" | b"==" | b"!=")
        || matches!(token, b"<<" | b">>" | b"~" | b"^" | b"|")
        || matches!(token, b"!" | b"&&" | b"||" | b"?" | b":")
}

pub(super) fn body(seq: &[Tok], params: &BTreeSet<String>) -> bool {
    !params.contains("__VA_ARGS__")
        && seq.iter().enumerate().all(|(i, token)| match token {
            Tok::Ident(name, literal_prefix) => *literal_prefix || params.contains(name),
            // A callable can also be parenthesized, as in (fn)(x).
            Tok::Open => i == 0 || !matches!(seq[i - 1], Tok::Ident(_, _) | Tok::Close),
            Tok::Close | Tok::Literal | Tok::Value => true,
            _ => false,
        })
}

// Text-only inputs have a separate conservative free-name scan. For purity, read the
// actual parameter list and replacement tokens in every dialect, just as for parsed files.
pub(super) fn permissive(after: &str) -> bool {
    parse_define(after).is_some_and(|p| {
        let params = p.params.into_iter().flatten().collect();
        !p.bad_params
            && !p.malformed
            && !p.complex
            && [Lex::Cxx, Lex::C17, Lex::C23].into_iter().all(|lex| {
                let mut seq = Vec::new();
                let read = tokenize_seq_lex(p.body, lex, Some(&mut seq));
                read.ok && !read.paste && body(&seq, &params)
            })
    })
}

impl MacroFacts {
    pub(super) fn has_purity_hazard(&self) -> bool {
        self.poisoned
            || self.control
            || self.unbalanced
            || self.loose_comma
            || self.arg_split
            || self.paren_open
    }
}
