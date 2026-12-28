//! Preprocessing punctuators by maximal munch (#829, [lex.pptoken]/3, C++ [lex.operators],
//! C 6.4.6): the next token is the longest sequence that can form one, so the second byte of a
//! longer token never starts another (`::>` is `::` `>`, never `:` `:>`; `<<%` is `<<` `%`).
//! The set is closed, so this is the whole table, not a list of instances; the digraphs
//! `<: :> <% %> %: %:%:` are entries of it like any other.
//!
//! Three readings differ: C++ (`::`, `.*`, `->*`, `<=>`, and the `<::` exception), C17 (none of
//! them) and C23 (`::`). The census unions the readings, so a hazard of any one counts.

/// The lexing reading of one pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Lex {
    Cxx,
    C17,
    C23,
}

impl Lex {
    pub(super) fn cxx(self) -> bool {
        self == Lex::Cxx
    }

    /// The readings a pass of the C dialect (`cxx` false) or the C++ dialect stands for.
    pub(super) fn readings(cxx: bool) -> &'static [Lex] {
        if cxx {
            &[Lex::Cxx]
        } else {
            &[Lex::C17, Lex::C23]
        }
    }
}

/// What a punctuator token is, for the structural stream.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Punct {
    /// `( ) { } [ ] ,` (the byte).
    Structural(u8),
    /// `<% %> <: :>`, carrying the bracket spelled.
    Digraph(u8),
    /// `##` or `%:%:`.
    Paste,
    /// Every other punctuator.
    Plain,
}

const FOUR: &[&[u8]] = &[b"%:%:"];
const THREE: &[(&[u8], Lex)] = &[
    (b"...", Lex::C17),
    (b"<<=", Lex::C17),
    (b">>=", Lex::C17),
    (b"->*", Lex::Cxx),
    (b"<=>", Lex::Cxx),
];
const TWO: &[&[u8]] = &[
    b"->", b"++", b"--", b"<<", b">>", b"<=", b">=", b"==", b"!=", b"&&", b"||", b"+=", b"-=",
    b"*=", b"/=", b"%=", b"^=", b"&=", b"|=", b"<:", b":>", b"<%", b"%>", b"%:", b"##",
];

/// The punctuator starting at `b[i]` and its length, `None` when the byte starts none (the
/// caller reads it as a one-byte other token).
pub(super) fn punct_at(b: &[u8], i: usize, lex: Lex) -> Option<(usize, Punct)> {
    let rest = &b[i..];
    // Most bytes start no longer token: every entry of the tables has one of these second.
    if !matches!(
        rest.get(1),
        Some(b'>' | b'+' | b'-' | b'<' | b'=' | b'&' | b'|' | b':' | b'%' | b'#' | b'.' | b'*')
    ) {
        return one_byte(rest[0]);
    }
    // C++ [lex.pptoken]/3.2: `<::` not followed by `:` or `>` is `<` then `::`.
    if lex == Lex::Cxx && rest.starts_with(b"<::") && !matches!(b.get(i + 3), Some(b':' | b'>')) {
        return Some((1, Punct::Plain));
    }
    for t in FOUR {
        if rest.starts_with(t) {
            return Some((4, Punct::Paste));
        }
    }
    for (t, only) in THREE {
        // `...`, `<<=`, `>>=` are in every reading; `->*` and `<=>` are C++ only.
        let ok = *only == Lex::C17 || *only == lex;
        if ok && rest.starts_with(t) {
            return Some((3, Punct::Plain));
        }
    }
    // `::` and `.*` (C++, and `::` in C23).
    if lex != Lex::C17 && rest.starts_with(b"::") {
        return Some((2, Punct::Plain));
    }
    if lex == Lex::Cxx && rest.starts_with(b".*") {
        return Some((2, Punct::Plain));
    }
    for t in TWO {
        if rest.starts_with(t) {
            return Some((
                2,
                match *t {
                    b"##" => Punct::Paste,
                    b"<%" => Punct::Digraph(b'{'),
                    b"%>" => Punct::Digraph(b'}'),
                    b"<:" => Punct::Digraph(b'['),
                    b":>" => Punct::Digraph(b']'),
                    _ => Punct::Plain,
                },
            ));
        }
    }
    one_byte(rest[0])
}

fn one_byte(byte: u8) -> Option<(usize, Punct)> {
    match byte {
        b'(' | b')' | b'{' | b'}' | b'[' | b']' | b',' => Some((1, Punct::Structural(byte))),
        b';' | b':' | b'?' | b'.' | b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'&' | b'|'
        | b'~' | b'!' | b'=' | b'<' | b'>' | b'#' => Some((1, Punct::Plain)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The longest entry of the tables, read without the shortcut for the second byte.
    #[test]
    fn every_punctuator_is_the_longest_entry() {
        let bytes = b"()[]{},;:?.+-*/%^&|~!=<># a";
        let entries = |lex: Lex| {
            let mut all: Vec<&[u8]> = FOUR.iter().chain(TWO).copied().collect();
            let only = |of: Lex| of == Lex::C17 || of == lex;
            all.extend(THREE.iter().filter(|(_, of)| only(*of)).map(|(t, _)| *t));
            all.extend((lex != Lex::C17).then_some(&b"::"[..]));
            all.extend((lex == Lex::Cxx).then_some(&b".*"[..]));
            all
        };
        for lex in [Lex::Cxx, Lex::C17, Lex::C23] {
            let entries = entries(lex);
            for n in 0..bytes.len().pow(4) {
                let text = [0, 1, 2, 3].map(|k| bytes[n / bytes.len().pow(k) % bytes.len()]);
                for text in [&text[..], &text[..1], &text[..2]] {
                    let split = lex == Lex::Cxx
                        && text.starts_with(b"<::")
                        && !matches!(text.get(3), Some(b':' | b'>'));
                    let longest = entries
                        .iter()
                        .filter(|t| text.starts_with(t))
                        .map(|t| t.len());
                    let one = (!matches!(text[0], b' ' | b'a')).then_some(1);
                    let expected = if split {
                        Some(1)
                    } else {
                        longest.max().or(one)
                    };
                    let found = punct_at(text, 0, lex).map(|(len, _)| len);
                    assert_eq!(
                        found,
                        expected,
                        "{lex:?} {:?}",
                        String::from_utf8_lossy(text)
                    );
                }
            }
        }
    }
}
