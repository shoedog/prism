use super::{Body, Parsed, RawDef, Tok};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

pub(super) fn definition(p: &Parsed<'_>, body: &Body, tokens: &[Tok]) -> Option<Vec<bool>> {
    let params = p.params.as_ref()?;
    let readable = body.ok && !body.hash && !body.paste && !p.bad_params && !p.malformed;
    let fixed = !p.complex && !params.iter().any(|p| p == "__VA_ARGS__");
    if !readable || !fixed || params.iter().collect::<BTreeSet<_>>().len() != params.len() {
        return None;
    }
    let mut groups = Vec::new();
    let mut uses = BTreeMap::new();
    for (i, token) in tokens.iter().enumerate() {
        let before = &tokens[..i];
        match token {
            Tok::Open => groups.push(Some(named(before, params))),
            Tok::LBrace | Tok::RBrace | Tok::Digraph(b'{' | b'}') => return None,
            Tok::LBracket | Tok::Digraph(b'[') => groups.push(None),
            Tok::Close | Tok::RBracket | Tok::Digraph(b']') => {
                groups.pop()?;
            }
            Tok::Ident(name, _) => {
                if matches!(
                    name.as_str(),
                    "class" | "struct" | "union" | "namespace" | "using" | "typedef"
                ) {
                    return None;
                }
                let valid = matches!(before.last(), Some(Tok::Open | Tok::Comma))
                    && matches!(tokens.get(i + 1), Some(Tok::Close | Tok::Comma))
                    && groups.last() == Some(&Some(true))
                    && !groups.contains(&Some(false));
                *uses.entry(name).or_insert(true) &= valid;
            }
            _ => {}
        }
    }
    let arguments = params.iter().map(|p| uses.get(p) == Some(&true));
    groups.is_empty().then(|| arguments.collect())
}

fn named(before: &[Tok], params: &[String]) -> bool {
    for pair in before.rchunks(2) {
        match pair {
            [Tok::Scope, Tok::Ident(name, false)] if !params.contains(name) => {}
            [Tok::Member, _] => return false,
            [.., Tok::Ident(name, false)] => return !params.contains(name),
            _ => return false,
        }
    }
    !before.is_empty()
}

/// The untrusted names of the repository and the slots that every definition forwards.
#[derive(Default)]
pub(super) struct MemberMacros {
    names: HashMap<String, Option<usize>>,
    slots: Vec<Vec<bool>>,
    pub(super) incomplete: bool,
}

/// The macros of GoogleTest that do more with an argument than evaluate it in the test. They count
/// also when the repository has no copy of GoogleTest. `EXPECT_CALL(mock, m(0))` calls
/// `mock.gmock_m(0)`, a release build drops the pattern of a debug death test, and the statement of
/// `EXPECT_FATAL_FAILURE` runs in a class of its own. The others with a public name keep every
/// argument, with and without `NDEBUG`, exceptions and death tests. Internal helpers paste names.
fn alters_call(name: &str) -> bool {
    const PUBLIC: [&str; 6] = [
        "EXPECT_CALL",
        "ON_CALL",
        "EXPECT_DEBUG_DEATH",
        "ASSERT_DEBUG_DEATH",
        "EXPECT_FATAL_FAILURE",
        "EXPECT_FATAL_FAILURE_ON_ALL_THREADS",
    ];
    PUBLIC.contains(&name) || name.starts_with("GTEST_") || name.starts_with("GMOCK_")
}

/// Whether `name` is a public one of GoogleTest. Its headers can define others.
pub(super) fn is_test_macro(name: &str) -> bool {
    const PREFIXES: [&str; 4] = ["EXPECT_", "ASSERT_", "TEST", "TYPED_TEST"];
    const NAMES: [&str; 5] = [
        "ADD_FAILURE",
        "ADD_FAILURE_AT",
        "FAIL",
        "SCOPED_TRACE",
        "SUCCEED",
    ];
    NAMES.contains(&name) || PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

impl MemberMacros {
    pub(super) fn new<'a>(
        definitions: impl Iterator<Item = (&'a str, &'a RawDef)>,
        incomplete: bool,
    ) -> Self {
        let mut by_name = HashMap::<_, Vec<_>>::new();
        for (name, def) in definitions {
            by_name.entry(name).or_default().push(def);
        }
        let mut macros = Self {
            incomplete,
            ..Self::default()
        };
        for (&name, definitions) in &by_name {
            let mut slots = definitions.iter().flat_map(|def| &def.forwarding);
            let wrapper = slots
                .next()
                .filter(|first| first.iter().any(|&slot| slot))
                .and_then(|first| {
                    let mut common = first.clone();
                    for args in slots {
                        common.truncate(args.len());
                        for (slot, &arg) in common.iter_mut().zip(args) {
                            *slot &= arg;
                        }
                    }
                    (common.iter().any(|&slot| slot)
                        && definitions.iter().all(|def| {
                            def.free
                                .iter()
                                .map(String::as_str)
                                .all(|dep| !by_name.contains_key(dep) && !alters_call(dep))
                        }))
                    .then(|| {
                        macros.slots.push(common);
                        macros.slots.len() - 1
                    })
                });
            macros.names.insert(name.to_owned(), wrapper);
        }
        macros
    }

    pub(super) fn defines(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }
}

struct Invocation {
    slots: usize,
    open: usize,
    end: usize,
    commas: Vec<usize>,
}

struct Hazard {
    at: usize,
    wrapper: Option<Invocation>,
}

/// The open groups, each with its hazard if that is a macro.
type Open = Vec<Option<usize>>;

/// The arms of a conditional: the groups before it, the most that an arm left open, and whether it
/// has an `#else`.
struct Arms {
    before: Open,
    deepest: Option<Open>,
    complete: bool,
}

/// Byte indexes over the written tokens, including tokens the parser could not place.
/// Only outermost groups determine the end of a statement. Nested groups still count
/// for forwarding, and a brace never protects a comma from the preprocessor.
#[derive(Default)]
pub(super) struct Groups {
    boundaries: Vec<usize>,
    outer: Vec<(usize, usize)>,
    hazards: Vec<Hazard>,
}

impl Groups {
    pub(super) fn new(source: &str, macros: &MemberMacros) -> Self {
        let mut index = Self::default();
        let mut tokens = Tokens::default();
        let mut groups = Open::new();
        let mut previous: Option<(usize, usize)> = None;
        let mut started = false;
        let mut conditionals = 0;
        let mut arms: Vec<Arms> = Vec::new();
        let mut split_statement = None;
        while let Some((at, token)) = tokens.next(source) {
            if let Written::Directive = token {
                if started {
                    index.hazards.push(Hazard { at, wrapper: None });
                }
                previous = None;
                continue;
            }
            if let Written::DirectiveName(name) = token {
                if let (true, Some(arm)) = (name.starts_with('e'), arms.last_mut()) {
                    // The next arm goes on where the `#if` stood, and the text behind `#endif`
                    // in the deepest group: an arm that closes more need not be the live one.
                    let left = std::mem::replace(&mut groups, arm.before.clone());
                    if arm
                        .deepest
                        .as_ref()
                        .is_none_or(|most| most.len() < left.len())
                    {
                        arm.deepest = Some(left);
                    }
                    arm.complete |= name == "else";
                    if name == "endif" {
                        let arm = arms.pop().unwrap();
                        let deepest = arm.deepest.unwrap_or_default();
                        if arm.complete || deepest.len() > groups.len() {
                            groups = deepest;
                        }
                    }
                    if let (false, Some(outer)) = (groups.is_empty(), index.outer.last_mut()) {
                        outer.1 = source.len();
                    }
                }
                match name {
                    "if" | "ifdef" | "ifndef" => {
                        conditionals += 1;
                        arms.push(Arms {
                            before: groups.clone(),
                            deepest: None,
                            complete: false,
                        });
                        if started && split_statement.is_none() {
                            split_statement = Some(conditionals);
                        }
                    }
                    "elif" | "elifdef" | "elifndef" | "else"
                        if conditionals > 0 && started && split_statement.is_none() =>
                    {
                        split_statement = Some(conditionals);
                    }
                    "endif" if conditionals > 0 => {
                        if split_statement == Some(conditionals) {
                            split_statement = None;
                        }
                        conditionals -= 1;
                    }
                    _ => {}
                }
                continue;
            }
            let before = previous.take();
            started = true;
            match token {
                Written::Punct(b'(') => {
                    if groups.is_empty() {
                        index.outer.push((at, source.len()));
                    }
                    if let Some((hazard, slots)) = before {
                        index.hazards[hazard].wrapper = Some(Invocation {
                            slots,
                            open: at,
                            end: source.len(),
                            commas: Vec::new(),
                        });
                        groups.push(Some(hazard));
                    } else {
                        groups.push(None);
                    }
                }
                Written::Punct(b')') => {
                    if let Some(wrapper) = groups.pop() {
                        if let Some(i) = wrapper {
                            index.hazards[i].wrapper.as_mut().unwrap().end = at + 1;
                        }
                        if groups.is_empty() {
                            index.outer.last_mut().unwrap().1 = at + 1;
                        }
                    }
                }
                Written::Punct(b',') => {
                    if let Some(Some(i)) = groups.last() {
                        index.hazards[*i].wrapper.as_mut().unwrap().commas.push(at);
                    }
                }
                // An arm can close a group and supply a semicolon while the live arm
                // still needs the earlier tokens. A conditional that started in this
                // statement cannot supply a boundary until it has ended.
                Written::Punct(b';' | b'{' | b'}')
                    if groups.is_empty() && split_statement.is_none() =>
                {
                    index.boundaries.push(tokens.offset);
                    started = false;
                }
                Written::Ident(name) => {
                    let altered = alters_call(name).then_some(&None);
                    if let Some(&slots) = altered.or_else(|| macros.names.get(name)) {
                        previous = slots.map(|slots| (index.hazards.len(), slots));
                        index.hazards.push(Hazard { at, wrapper: None });
                    }
                }
                Written::Uncertain => index.hazards.push(Hazard { at, wrapper: None }),
                _ => {}
            }
        }
        index
    }

    pub(super) fn admits(&self, call: Range<usize>, macros: &MemberMacros) -> bool {
        let before = self.boundaries.partition_point(|&end| end <= call.start);
        let start = before.checked_sub(1).map_or(0, |i| self.boundaries[i]);
        let end = self.outer[..self.outer.partition_point(|&(open, _)| open < call.start)]
            .last()
            .filter(|&&(_, end)| end > call.start)
            .map_or(call.end, |&(_, end)| end);
        let first = self.hazards.partition_point(|hazard| hazard.at < start);
        let last = self.hazards.partition_point(|hazard| hazard.at < end);
        self.hazards[first..last].iter().all(|hazard| {
            hazard.wrapper.as_ref().is_some_and(|wrapper| {
                wrapper.open < call.start
                    && call.start < wrapper.end
                    && macros.slots[wrapper.slots]
                        .get(wrapper.commas.partition_point(|&comma| comma < call.start))
                        == Some(&true)
            })
        })
    }
}

enum Written<'a> {
    Ident(&'a str),
    Punct(u8),
    Directive,
    DirectiveName(&'a str),
    Other,
    Uncertain,
}

#[derive(Default)]
struct Tokens {
    offset: usize,
    directive: bool,
    directive_name: bool,
}

impl Tokens {
    fn next<'a>(&mut self, source: &'a str) -> Option<(usize, Written<'a>)> {
        use super::{
            ident_end, is_ident_start, is_raw_prefix, pp_number_end, punct_at, raw_string_end, Lex,
            Punct,
        };

        let bytes = source.as_bytes();
        while self.offset < bytes.len() {
            let at = self.offset;
            let rest = &bytes[at..];
            let byte = rest[0];
            self.offset += 1;
            let token = match byte {
                b'(' | b')' | b'{' | b'}' | b',' | b';' => Written::Punct(byte),
                b'\r' | b'\n' => {
                    self.directive = false;
                    self.directive_name = false;
                    continue;
                }
                b' ' | b'\t' | 0x0b | 0x0c => continue,
                b'/' if rest.starts_with(b"/*") => {
                    self.offset = source[at + 2..]
                        .find("*/")
                        .map_or(bytes.len(), |end| at + end + 4);
                    continue;
                }
                b'/' if rest.starts_with(b"//") => {
                    self.offset = line_end(bytes, at + 2);
                    continue;
                }
                b'\\' if continuation(bytes, self.offset).is_some() => {
                    self.offset = continuation(bytes, self.offset).unwrap();
                    Written::Uncertain
                }
                b'0'..=b'9' | b'.'
                    if byte != b'.' || rest.get(1).is_some_and(u8::is_ascii_digit) =>
                {
                    self.offset = pp_number_end(bytes, self.offset, true);
                    Written::Other
                }
                b'"' | b'\'' => {
                    self.offset = quoted_end(bytes, at);
                    Written::Other
                }
                _ if is_ident_start(bytes, at) => {
                    self.offset = ident_end(bytes, at);
                    let name = &source[at..self.offset];
                    match bytes.get(self.offset) {
                        Some(b'"') if is_raw_prefix(name) => {
                            self.offset = raw_string_end(bytes, self.offset, &[])
                                .map_or(bytes.len(), |end| ident_end(bytes, end));
                            Written::Other
                        }
                        Some(b'"' | b'\'') if matches!(name, "L" | "u8" | "u" | "U") => {
                            self.offset = quoted_end(bytes, self.offset);
                            Written::Other
                        }
                        _ => Written::Ident(name),
                    }
                }
                _ => {
                    let (len, punct) = punct_at(bytes, at, Lex::Cxx).unwrap_or((1, Punct::Plain));
                    self.offset = at + len;
                    match punct {
                        Punct::Structural(b) | Punct::Digraph(b) => Written::Punct(b),
                        Punct::Plain
                            if matches!(&bytes[at..self.offset], b"#" | b"%:")
                                || rest.starts_with(b"??=") =>
                        {
                            if !self.directive {
                                self.directive = true;
                                self.directive_name = true;
                                if rest.starts_with(b"??=") {
                                    self.offset = at + 3;
                                }
                                return Some((at, Written::Directive));
                            }
                            Written::Other
                        }
                        _ => Written::Other,
                    }
                }
            };
            if !self.directive {
                return Some((at, token));
            }
            if self.directive_name && !matches!(token, Written::Uncertain) {
                self.directive_name = false;
                if let Written::Ident(name) = token {
                    return Some((at, Written::DirectiveName(name)));
                }
            }
        }
        None
    }
}

fn quoted_end(bytes: &[u8], start: usize) -> usize {
    let quote = bytes[start];
    let mut at = start + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at = continuation(bytes, at + 1).unwrap_or(at + 2),
            b if b == quote => return super::ident_end(bytes, at + 1),
            b'\r' | b'\n' => break,
            _ => at += 1,
        }
    }
    at.min(bytes.len())
}

fn continuation(bytes: &[u8], mut at: usize) -> Option<usize> {
    while matches!(bytes.get(at), Some(b' ' | b'\t' | 0x0b | 0x0c)) {
        at += 1;
    }
    match bytes.get(at) {
        Some(b'\n') => Some(at + 1),
        Some(b'\r') => Some(at + 1 + usize::from(bytes.get(at + 1) == Some(&b'\n'))),
        _ => None,
    }
}

fn line_end(bytes: &[u8], mut at: usize) -> usize {
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\n' | b'\r' => break,
            b'\\' => at = continuation(bytes, at + 1).unwrap_or(at + 1),
            _ => at += 1,
        }
    }
    at
}
