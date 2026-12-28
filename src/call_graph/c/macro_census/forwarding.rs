use super::{tokenize_seq, Body, Parsed, Tok};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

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
            Tok::LBrace | Tok::LBracket | Tok::Digraph(b'{' | b'[') => groups.push(None),
            Tok::Close | Tok::RBrace | Tok::RBracket | Tok::Digraph(b'}' | b']') => {
                groups.pop()?;
            }
            Tok::Ident(name, _) => {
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

/// The parenthesis groups of a file in the order of their `(`: its byte, the byte of its `)`, and
/// the group around it. The written tokens count, also those that the grammar could not place.
#[derive(Default)]
pub(super) struct Groups(Vec<(usize, usize, Option<usize>)>);

impl Groups {
    pub(super) fn new(parsed: &ParsedFile) -> Self {
        let (mut groups, mut open) = (Vec::new(), None);
        let mut cursor = parsed.tree.walk();
        loop {
            let node = cursor.node();
            match node.kind() {
                "(" if !node.is_missing() => {
                    groups.push((node.start_byte(), usize::MAX, open));
                    open = Some(groups.len() - 1);
                }
                ")" if !node.is_missing() => {
                    if let Some(last) = open {
                        groups[last].1 = node.start_byte();
                        open = groups[last].2;
                    }
                }
                _ => {}
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return Self(groups);
                }
            }
        }
    }

    /// The bytes of every `(` whose group holds `byte`, from the inside out.
    fn around(&self, byte: usize) -> impl Iterator<Item = usize> + '_ {
        let last = self.0.partition_point(|(open, ..)| *open < byte);
        std::iter::successors(last.checked_sub(1), |group| self.0[*group].2)
            .filter(move |group| self.0[*group].1 > byte)
            .map(|group| self.0[group].0)
    }

    /// Whether `passes` holds for the callee of every group around `call` and the text between.
    pub(super) fn forward(
        &self,
        parsed: &ParsedFile,
        call: Node<'_>,
        passes: impl Fn(&str, &str) -> bool,
    ) -> bool {
        self.around(call.start_byte()).all(|open| {
            let root = parsed.tree.root_node();
            let Some(node) = root.descendant_for_byte_range(open, open + 1) else {
                return false;
            };
            let Some(callee) = preceding(node).filter(|n| !n.kind().starts_with("preproc_")) else {
                return true;
            };
            let mut start = callee;
            while let Some(op) = preceding(start).filter(|n| matches!(n.kind(), "::" | "." | "->"))
            {
                start = preceding(op).filter(|n| n.is_named()).unwrap_or(op);
            }
            let text = &parsed.source[start.start_byte()..callee.end_byte()];
            let boundary = text.ends_with(';') || callee.kind().ends_with("_statement");
            boundary || passes(text, &parsed.source[open..call.start_byte()])
        })
    }
}

pub(super) fn argument_slot(prefix: &str) -> Option<usize> {
    let mut tokens = Vec::new();
    let body = tokenize_seq(prefix, true, Some(&mut tokens));
    let (mut depth, mut index) = (0, 0);
    for token in tokens {
        depth += i32::from(token == Tok::Open) - i32::from(token == Tok::Close);
        index += usize::from(depth == 1 && token == Tok::Comma);
    }
    (body.ok && !body.hash && !prefix.contains("??=") && depth > 0).then_some(index)
}

fn preceding(node: Node<'_>) -> Option<Node<'_>> {
    std::iter::successors(Some(node), Node::parent)
        .flat_map(|node| std::iter::successors(node.prev_sibling(), Node::prev_sibling))
        .find(|node| node.kind() != "comment")
}
