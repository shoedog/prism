//! How many arguments a C++ function takes, read from its parameter list as written (#1331).
//!
//! A list is read from its text and not from its nodes: a `.h` file is parsed as C, and there a
//! default argument or a template type is a syntax error.

use super::ParsedFile;
use serde::{Deserialize, Serialize};
use tree_sitter::Node;

/// The numbers of arguments that a parameter list takes. `max` is `None` for `...` and packs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Arity {
    pub min: usize,
    pub max: Option<usize>,
}

impl Arity {
    pub(crate) fn takes(self, arguments: usize) -> bool {
        self.min <= arguments && self.max.is_none_or(|max| arguments <= max)
    }
}

/// A function definition as an overload.
pub(crate) struct CppDefinition<'a> {
    /// Where its declarator starts. A template is listed twice, with and without its
    /// `template <..>`; both have this byte in common.
    pub at: usize,
    pub destructor: bool,
    /// The text between the parentheses.
    pub parameters: &'a str,
}

impl ParsedFile {
    /// `node` is a function node of a C or C++ file.
    pub(crate) fn cpp_definition(&self, node: Node<'_>) -> Option<CppDefinition<'_>> {
        let mut cursor = node.walk();
        let definition = match node.kind() {
            "template_declaration" => node
                .children(&mut cursor)
                .find(|c| c.kind() == "function_definition")?,
            _ => node,
        };
        // The declarator next to the name is the last one: `int (*f(int a))(double)`.
        let mut next = definition.child_by_field_name("declarator");
        let mut found = None;
        while let Some(declarator) = next {
            if declarator.kind() == "function_declarator" {
                found = Some(declarator);
            }
            next = declarator.child_by_field_name("declarator").or_else(|| {
                let mut cursor = declarator.walk();
                let inner = declarator
                    .named_children(&mut cursor)
                    .find(|c| c.kind().ends_with("_declarator"));
                inner
            });
        }
        let found = found?;
        let list = found.child_by_field_name("parameters")?;
        let text = self.source.get(list.byte_range())?;
        let name = found.child_by_field_name("declarator")?;
        // Parsed as C, the `~` stands before the declarator.
        let before = self.source.get(..found.start_byte())?.trim_end();
        Some(CppDefinition {
            at: found.start_byte(),
            destructor: self.node_text(&name).contains('~') || before.ends_with('~'),
            parameters: text.strip_prefix('(')?.strip_suffix(')')?,
        })
    }
}

/// `text` is a parameter list without its parentheses. `None` if the count is not plain.
pub(crate) fn arity(text: &str) -> Option<Arity> {
    let mut arity = Arity {
        min: 0,
        max: Some(0),
    };
    let mut parameters = split(text)?;
    if parameters.len() == 1 && matches!(parameters[0].text.trim(), "" | "void") {
        parameters.clear();
    }
    for parameter in &parameters {
        if parameter.text.trim().is_empty() {
            return None;
        }
        if parameter.text.contains("...") {
            arity.max = None;
        } else {
            arity.max = arity.max.map(|max| max + 1);
            arity.min += usize::from(!parameter.default);
        }
    }
    Some(arity)
}

struct Parameter {
    text: String,
    default: bool,
}

/// The parts between the commas of `text`, without comments and literals.
fn split(text: &str) -> Option<Vec<Parameter>> {
    let new = || Parameter {
        text: String::new(),
        default: false,
    };
    let mut out = vec![new()];
    let (mut brackets, mut angles, mut less) = (0usize, 0usize, false);
    let mut chars = text.chars().peekable();
    let mut last = ' ';
    while let Some(c) = chars.next() {
        let part = out.last_mut()?;
        match c {
            '/' if chars.peek() == Some(&'/') => while chars.next().is_some_and(|c| c != '\n') {},
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut star = false;
                loop {
                    match chars.next()? {
                        '/' if star => break,
                        c => star = c == '*',
                    }
                }
            }
            // Not the `'` of `1'000`.
            '"' | '\'' if !(c == '\'' && last.is_ascii_digit()) => {
                part.text.push(c);
                skip_literal(&mut chars, c);
            }
            // A directive can give the list two forms.
            '#' => return None,
            ',' if brackets == 0 && angles == 0 => {
                // `= A<x, y>()`: a comparison or a template.
                if less {
                    return None;
                }
                out.push(new());
            }
            _ => {
                match c {
                    '(' | '[' | '{' => brackets += 1,
                    ')' | ']' | '}' => brackets = brackets.checked_sub(1)?,
                    '=' if brackets == 0 && angles == 0 => part.default = true,
                    '<' if brackets == 0 && part.default => less = true,
                    '<' if brackets == 0 => angles += 1,
                    '>' if brackets == 0 && last != '-' => angles = angles.saturating_sub(1),
                    _ => {}
                }
                part.text.push(c);
            }
        }
        last = c;
    }
    (brackets == 0 && angles == 0).then_some(out)
}

fn skip_literal(rest: &mut impl Iterator<Item = char>, quote: char) {
    while let Some(c) = rest.next().filter(|c| *c != quote) {
        if c == '\\' {
            rest.next();
        }
    }
}

/// `text` with every literal empty: a parenthesis or a word in it means nothing.
pub(crate) fn without_literals(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        let digits = c == '\'' && out.ends_with(|c: char| c.is_ascii_digit());
        out.push(c);
        if matches!(c, '"' | '\'') && !digits {
            skip_literal(&mut chars, c);
            out.push(c);
        }
    }
    out
}

/// Every `name(..)` in `text` as the name and the byte after its parenthesis.
pub(crate) fn names_before_lists(text: &str) -> impl Iterator<Item = (&str, usize)> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();
    text.match_indices('(').filter_map(move |(at, _)| {
        let end = bytes[..at].iter().rposition(|b| !b.is_ascii_whitespace())? + 1;
        let start = bytes[..end].iter().rposition(|b| !word(*b));
        let start = start.map_or(0, |s| s + 1);
        (start < end).then(|| (&text[start..end], at + 1))
    })
}

/// `text` up to the parenthesis that closes the list it starts in.
pub(crate) fn to_closing(text: &str) -> Option<&str> {
    let mut depth = 0usize;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' if depth == 0 => return Some(&text[..at]),
            b')' => depth -= 1,
            b';' => return None,
            _ => {}
        }
    }
    None
}

/// What stands between the last parenthesis of `text` and the one that opens it.
pub(crate) fn last_list(text: &str) -> Option<&str> {
    let text = text.strip_suffix(')')?;
    let mut depth = 0usize;
    for (at, byte) in text.bytes().enumerate().rev() {
        match byte {
            b')' => depth += 1,
            b'(' if depth == 0 => return Some(&text[at + 1..]),
            b'(' => depth -= 1,
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arity_of_a_written_list() {
        let table: &[(&str, Option<(usize, Option<usize>)>)] = &[
            ("", Some((0, Some(0)))),
            ("void", Some((0, Some(0)))),
            (" /* a, b */ ", Some((0, Some(0)))),
            ("void* p", Some((1, Some(1)))),
            ("int a, char const* b", Some((2, Some(2)))),
            ("std::map<int, long> m, int b", Some((2, Some(2)))),
            ("void (*f)(int, int), int", Some((2, Some(2)))),
            ("int a, int b = 3, int c = g(1, 2)", Some((1, Some(3)))),
            (
                "char c = ',', const char* s = \"a,\\\"b\"",
                Some((0, Some(2))),
            ),
            ("int a = 1'000, int b = 2'000", Some((0, Some(2)))),
            ("V v = {1, 2}", Some((0, Some(1)))),
            ("const char* f, ...", Some((1, None))),
            ("int n, Args&&... args", Some((1, None))),
            (
                "std::function<auto(int) -> int> f, int b",
                Some((2, Some(2))),
            ),
            ("int a, // one, two\n int b", Some((2, Some(2)))),
            ("std::enable_if_t<(N > 3), int> x", Some((1, Some(1)))),
            // Not plain: a template or two comparisons, a directive.
            ("M m = std::map<int, int>()", None),
            ("int a\n#ifdef X\n, int b\n#endif\n", None),
        ];
        for (text, expected) in table {
            let found = arity(text).map(|a| (a.min, a.max));
            assert_eq!(found, *expected, "{text}");
        }
    }
}
