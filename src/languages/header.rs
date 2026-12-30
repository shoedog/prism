//! The language of a `.h` file, by what stands in it (#529). It is C++ if a construct that C does
//! not have stands outside of the branches that only a C++ compiler reads. Undecided is C.

use super::Language;
use std::collections::BTreeSet;
use std::ops::Range;

impl Language {
    /// The language of a file. The text decides for `.h`, the path for all others, so no other file
    /// can change it.
    pub fn detect(path: &str, source: &str) -> Option<Self> {
        let language = Self::from_path(path)?;
        let header = language == Self::C && path.ends_with(".h");
        Some(if header && is_cpp(source) {
            Self::Cpp
        } else {
            language
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Word,
    Other,
    /// A string, a character or a number.
    Literal,
    /// `#if`, `#else` and `#endif`, without text.
    Open,
    Else,
    End,
}

struct Token {
    kind: Kind,
    at: Range<usize>,
}

/// Whether the header holds a namespace, a class, a template head, or a struct or union with a
/// function body in it.
fn is_cpp(source: &str) -> bool {
    visible(source).is_some_and(|tokens| Reader::new(source, &tokens).signal())
}

/// One `#if` that is still open.
#[derive(Default)]
struct Branches {
    /// One of its conditions so far asks for the language.
    language: bool,
}

/// The tokens that no condition on the language hides; `None` if the text does not add up.
fn visible(source: &str) -> Option<Vec<Token>> {
    let mut derived = BTreeSet::from(["__cplusplus".to_string()]);
    loop {
        // A macro can stand for one that is defined further down.
        let known = derived.len();
        let out = visible_with(source, &mut derived)?;
        if derived.len() == known {
            return Some(out);
        }
    }
}

fn visible_with(source: &str, derived: &mut BTreeSet<String>) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let mut open: Vec<Branches> = Vec::new();
    let mut scan = Scanner::new(source);
    while let Some(piece) = scan.next()? {
        let tokens = match piece {
            Piece::Token(token) => {
                if !open.iter().any(|b| b.language) {
                    out.push(token);
                }
                continue;
            }
            Piece::Directive(tokens) => tokens,
        };
        let Some((directive, operands)) = tokens.split_first() else {
            continue;
        };
        let hidden = open.iter().any(|b| b.language);
        match unspliced(&source[directive.at.clone()]).as_str() {
            "if" | "ifdef" | "ifndef" => {
                open.push(Branches {
                    language: cpp_condition(source, operands, derived),
                });
                out.push(mark(Kind::Open));
            }
            "elif" | "elifdef" | "elifndef" => {
                open.last_mut()?.language |= cpp_condition(source, operands, derived);
                out.push(mark(Kind::Else));
            }
            "else" => {
                open.last_mut()?;
                out.push(mark(Kind::Else));
            }
            "endif" => {
                open.pop()?;
                out.push(mark(Kind::End));
            }
            "define" => {
                if let Some((name, replacement)) = operands.split_first() {
                    if name.kind == Kind::Word
                        && (hidden || cpp_condition(source, replacement, derived))
                    {
                        derived.insert(unspliced(&source[name.at.clone()]));
                    }
                }
            }
            _ => {}
        }
    }
    open.is_empty().then_some(out)
}

/// The same predicates count in a directive and in the replacement of a local alias.
fn cpp_condition(source: &str, tokens: &[Token], derived: &BTreeSet<String>) -> bool {
    let written = |token: &Token| &source[token.at.clone()];
    tokens.iter().enumerate().any(|(i, token)| {
        if token.kind != Kind::Word {
            return false;
        }
        let word = unspliced(written(token));
        derived.contains(&word)
            || word == "__GNUG__"
            || word.starts_with("__cpp_")
            || (matches!(word.as_str(), "__has_feature" | "__has_extension")
                && tokens.get(i + 1..i + 4).is_some_and(|args| {
                    written(&args[0]) == "("
                        && args[1].kind == Kind::Word
                        && unspliced(written(&args[1])).starts_with("cxx_")
                        && written(&args[2]) == ")"
                }))
    })
}

fn mark(kind: Kind) -> Token {
    Token { kind, at: 0..0 }
}

fn unspliced(text: &str) -> String {
    text.replace("\\\r\n", "").replace("\\\n", "")
}

enum Piece {
    Token(Token),
    Directive(Vec<Token>),
}

struct Scanner<'a> {
    bytes: &'a [u8],
    at: usize,
    line_start: bool,
}

fn is_word(b: u8) -> bool {
    b == b'_' || b == b'$' || b.is_ascii_alphanumeric() || b >= 0x80
}

impl<'a> Scanner<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            bytes: source.as_bytes(),
            at: 0,
            line_start: true,
        }
    }

    fn peek(&self, ahead: usize) -> u8 {
        self.bytes.get(self.at + ahead).copied().unwrap_or(0)
    }

    fn hash_digraph(&self) -> usize {
        match &self.bytes[self.at..] {
            [b'%', b':', b'%', b':', ..] => 4,
            [b'%', b':', ..] => 2,
            _ => 0,
        }
    }

    /// The length of a line break that a `\\` in front of it takes away.
    fn splice(&self) -> usize {
        match (self.peek(0), self.peek(1), self.peek(2)) {
            (b'\\', b'\n', _) => 2,
            (b'\\', b'\r', b'\n') => 3,
            _ => 0,
        }
    }

    /// Goes on to the next token. Gives back whether a line ended before it. `None`: a comment
    /// without an end.
    fn blank(&mut self) -> Option<bool> {
        let mut ended = false;
        while self.at < self.bytes.len() {
            let splice = self.splice();
            if splice > 0 {
                self.at += splice;
            } else if self.peek(0) == b'\n' {
                ended = true;
                self.at += 1;
            } else if self.peek(0).is_ascii_whitespace() {
                self.at += 1;
            } else if self.peek(0) == b'/' && self.peek(1) == b'/' {
                while self.at < self.bytes.len() && self.peek(0) != b'\n' {
                    self.at += self.splice().max(1);
                }
            } else if self.peek(0) == b'/' && self.peek(1) == b'*' {
                let rest = &self.bytes[self.at + 2..];
                self.at += 4 + rest.windows(2).position(|w| w == b"*/")?;
            } else {
                break;
            }
        }
        Some(ended)
    }

    /// The outer `None`: the text does not add up; the inner one: the end.
    #[allow(clippy::option_option)]
    fn next(&mut self) -> Option<Option<Piece>> {
        self.line_start |= self.blank()?;
        if self.at >= self.bytes.len() {
            return Some(None);
        }
        let directive = match (self.peek(0), self.hash_digraph()) {
            (b'#', _) => 1,
            (_, 2) => 2,
            _ => 0,
        };
        if self.line_start && directive > 0 {
            self.at += directive;
            let mut tokens = Vec::new();
            // A directive ends with its line; an apostrophe in `#error don't` opens nothing.
            loop {
                if self.blank()? || self.at >= self.bytes.len() {
                    break;
                }
                let start = self.at;
                match self.token() {
                    Some(token) => tokens.push(token),
                    None => self.at = start + 1,
                }
            }
            self.line_start = true;
            return Some(Some(Piece::Directive(tokens)));
        }
        self.line_start = false;
        Some(Some(Piece::Token(self.token()?)))
    }

    fn token(&mut self) -> Option<Token> {
        let start = self.at;
        let mut kind = Kind::Other;
        let first = self.peek(0);
        if first.is_ascii_digit() || (first == b'.' && self.peek(1).is_ascii_digit()) {
            kind = Kind::Literal;
            loop {
                let sign = matches!(self.peek(0), b'e' | b'E' | b'p' | b'P')
                    && matches!(self.peek(1), b'+' | b'-');
                let separator = self.peek(0) == b'\'' && is_word(self.peek(1));
                if sign || separator {
                    self.at += 2;
                } else if is_word(self.peek(0)) || self.peek(0) == b'.' {
                    self.at += 1;
                } else {
                    break;
                }
            }
        } else if is_word(first) {
            kind = Kind::Word;
            while is_word(self.peek(0)) || self.splice() > 0 {
                self.at += self.splice().max(1);
            }
            let prefix = &self.bytes[start..self.at];
            let raw = matches!(prefix, b"R" | b"LR" | b"uR" | b"UR" | b"u8R");
            let plain = matches!(prefix, b"L" | b"u" | b"U" | b"u8");
            if raw && self.peek(0) == b'"' {
                self.raw_string()?;
                kind = Kind::Literal;
            } else if plain && matches!(self.peek(0), b'"' | b'\'') {
                self.quoted()?;
                kind = Kind::Literal;
            }
        } else if matches!(first, b'"' | b'\'') {
            self.quoted()?;
            kind = Kind::Literal;
        } else {
            // Keep the scope, arrow and hash digraphs together.
            let two =
                (first == b':' && self.peek(1) == b':') || (first == b'-' && self.peek(1) == b'>');
            self.at += self.hash_digraph().max(1 + usize::from(two));
        }
        Some(Token {
            kind,
            at: start..self.at,
        })
    }

    fn quoted(&mut self) -> Option<()> {
        let quote = self.peek(0);
        self.at += 1;
        while self.peek(0) != quote {
            if self.at >= self.bytes.len() || self.peek(0) == b'\n' {
                return None;
            }
            let splice = self.splice();
            self.at += match self.peek(0) {
                _ if splice > 0 => splice,
                b'\\' => 2,
                _ => 1,
            };
        }
        self.at += 1;
        Some(())
    }

    /// `R"name( .. )name"`.
    fn raw_string(&mut self) -> Option<()> {
        let rest = &self.bytes[self.at + 1..];
        let open = rest.iter().take(17).position(|b| *b == b'(')?;
        let mut end = vec![b')'];
        end.extend(&rest[..open]);
        end.push(b'"');
        let close = rest.windows(end.len()).position(|w| w == end)?;
        self.at += 1 + close + end.len();
        Some(())
    }
}

/// Reads the visible tokens.
struct Reader<'a> {
    text: Vec<&'a str>,
    kinds: Vec<Kind>,
    /// The conditions, each with the token that follows it.
    marks: Vec<(usize, Kind)>,
}

impl<'a> Reader<'a> {
    /// Without attributes or alignment specifiers.
    fn new(source: &'a str, tokens: &[Token]) -> Self {
        let mut marks = Vec::new();
        let mut written = Vec::new();
        for token in tokens {
            match token.kind {
                Kind::Open | Kind::Else | Kind::End => marks.push((written.len(), token.kind)),
                _ => written.push(token),
            }
        }
        let all: Vec<_> = written.iter().map(|t| &source[t.at.clone()]).collect();
        let mut out = Self {
            text: Vec::new(),
            kinds: Vec::new(),
            marks: Vec::new(),
        };
        let mut marks = marks.into_iter().peekable();
        let mut i = 0;
        while i < all.len() {
            while let Some((_, kind)) = marks.next_if(|(at, _)| *at <= i) {
                out.marks.push((out.text.len(), kind));
            }
            let attribute = matches!(
                all[i],
                "__attribute__" | "__declspec" | "alignas" | "_Alignas"
            ) && all.get(i + 1) == Some(&"(");
            if attribute || (all[i] == "[" && all.get(i + 1) == Some(&"[")) {
                i = closing(&all, i + usize::from(attribute)) + 1;
                continue;
            }
            out.text.push(all[i]);
            out.kinds.push(written[i].kind);
            i += 1;
        }
        let end = out.text.len();
        out.marks.extend(marks.map(|(_, kind)| (end, kind)));
        out
    }

    fn at(&self, i: usize) -> &'a str {
        self.text.get(i).copied().unwrap_or("")
    }

    fn name(&self, i: usize) -> bool {
        self.kinds.get(i) == Some(&Kind::Word)
    }

    fn before(&self, i: usize) -> &'a str {
        i.checked_sub(1).map_or("", |i| self.at(i))
    }

    fn signal(&self) -> bool {
        // For each open `{` the name of the struct or union whose body it is.
        let mut bodies: Vec<Option<&str>> = Vec::new();
        let mut statement = 0;
        // Each branch of a condition starts with the bodies that were open before it.
        let mut before = Vec::new();
        let mut marks = self.marks.iter().peekable();
        for i in 0..self.text.len() {
            while let Some((_, kind)) = marks.next_if(|(at, _)| *at == i) {
                match kind {
                    Kind::Open => before.push(bodies.clone()),
                    Kind::Else => {
                        if let Some(open) = before.last() {
                            bodies.clone_from(open);
                        }
                        statement = i;
                    }
                    _ => {
                        before.pop();
                    }
                }
            }
            match self.at(i) {
                "namespace" if self.namespace(i) => return true,
                "class" if self.class(i) => return true,
                "template" if self.template(i) => return true,
                "{" => {
                    if let Some(Some(name)) = bodies.last() {
                        if self.function(statement, i, name) {
                            return true;
                        }
                    }
                    bodies.push(self.struct_name(statement, i));
                    statement = i + 1;
                }
                "}" => {
                    bodies.pop();
                    statement = i + 1;
                }
                ";" => statement = i + 1,
                _ => {}
            }
        }
        false
    }

    /// `namespace {`, `namespace a::inline b {`.
    fn namespace(&self, i: usize) -> bool {
        if matches!(
            self.before(i),
            "struct" | "union" | "enum" | "." | "->" | "@"
        ) {
            return false;
        }
        let mut next = i + 1;
        loop {
            if self.name(next) || self.at(next) == "::" {
                next += 1;
            } else if self.at(next) == "(" && self.name(next - 1) && next > i + 2 {
                // `namespace a VISIBILITY(x) {`.
                next = closing(&self.text, next) + 1;
            } else {
                return self.at(next) == "{";
            }
        }
    }

    /// `class X {`, `class EXPORT(x) X final : public B<int> {`.
    fn class(&self, i: usize) -> bool {
        !matches!(
            self.before(i),
            "struct" | "union" | "enum" | "." | "->" | "@"
        ) && (self.body(i, true).is_some()
            || (self.before(i) == "typedef" && self.at(i + 1) == "{"))
    }

    /// The `{` of the class, struct or union whose keyword is `i`, and its name. A struct with a
    /// `(` in its head is taken for the result of a function, but for `struct EXPORT(x) S {`.
    fn body(&self, i: usize, calls: bool) -> Option<(usize, &'a str)> {
        let mut next = i + 1;
        let mut name = "";
        loop {
            match self.at(next) {
                "(" if (calls || next == i + 2) && !name.is_empty() => {
                    next = closing(&self.text, next) + 1;
                    name = "";
                }
                "<" => next = self.angles(next)?,
                "::" => next += 1,
                "{" => return (!calls || !name.is_empty()).then_some((next, name)),
                ":" if !name.is_empty() => {
                    // The bases.
                    while !matches!(self.at(next), "{" | "" | ";" | "=" | "}") {
                        next += 1;
                    }
                    return (self.at(next) == "{").then_some((next, name));
                }
                "final" => next += 1,
                _ if self.name(next) => {
                    name = self.at(next);
                    next += 1;
                }
                _ => return None,
            }
        }
    }

    /// Behind the `>` that closes the `<` in `i`.
    fn angles(&self, mut i: usize) -> Option<usize> {
        let mut depth = 0;
        loop {
            match self.at(i) {
                "<" => depth += 1,
                ">" => depth -= 1,
                "" | ";" | "{" => return None,
                _ => {}
            }
            i += 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }

    /// `template <typename T`, `template <>`, `template <int N`, `template <std::size_t N> struct`.
    /// C can compare a variable with this name, but not at the start of a declaration.
    fn template(&self, i: usize) -> bool {
        let before = self.before(i);
        let starts = matches!(before, "" | ";" | "{" | "}" | ">" | ")" | ":")
            || (self.name(i - 1) && before != "return");
        starts
            && self.at(i + 1) == "<"
            && (matches!(self.at(i + 2), "typename" | "class" | "template" | ">")
                || (self.name(i + 2) && self.name(i + 3))
                || self.angles(i + 1).is_some_and(|end| self.name(end)))
    }

    /// The name of the struct or union whose body `open` opens; empty without a name.
    fn struct_name(&self, statement: usize, open: usize) -> Option<&'a str> {
        (statement..open)
            .filter(|i| matches!(self.at(*i), "struct" | "union"))
            .find_map(|i| self.body(i, false).filter(|(body, _)| *body == open))
            .map(|(_, name)| name)
    }

    /// Whether the member of `class` from `statement` to the `{` is a function: `int f(..) const {`,
    /// `S(..) : a(1) {`. `MACRO(x) {` is none.
    fn function(&self, statement: usize, open: usize, class: &str) -> bool {
        let mut list = statement;
        while self.at(list) != "(" {
            // `decltype(x) f() {`, `explicit(false) S() {`.
            let skips =
                matches!(self.at(list), "decltype" | "explicit") && self.at(list + 1) == "(";
            list = match skips {
                true => closing(&self.text, list + 1) + 1,
                false => list + 1,
            };
            if list >= open {
                return false;
            }
        }
        let head = statement..list;
        let close = closing(&self.text, list);
        let tag = |i| matches!(self.at(i), "struct" | "union" | "enum");
        // An annotated aggregate owns this brace only if its head reaches the body.
        if tag(close + 1)
            && self
                .body(close + 1, false)
                .is_some_and(|(body, _)| body == open)
        {
            return false;
        }
        if head.clone().any(|i| self.at(i) == "operator") {
            return true;
        }
        // `struct T EXPORT(x) {` is a type, `struct T *f() {` a function.
        let result = matches!(self.before(list - 1), "*" | "&");
        !head.clone().any(|i| matches!(self.at(i), "=" | "typedef") || (tag(i) && !result))
            && !head.is_empty()
            && self.name(list - 1)
            && (head.len() > 1 || self.at(list - 1) == class)
            // `int (*f)(int)` has its first list around the name.
            && !matches!(self.at(list + 1), "*" | "^" | "&")
            && close < open
    }
}

/// Where the bracket that opens in `i` closes; the end if it does not.
fn closing(text: &[&str], i: usize) -> usize {
    let mut depth = 0;
    for (at, token) in text.iter().enumerate().skip(i) {
        match *token {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return at;
        }
    }
    text.len()
}

#[cfg(test)]
#[path = "header_tests.rs"]
mod tests;
