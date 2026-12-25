//! Rule O (#1219): a later plain write cannot reach an earlier direct local
//! read in the same activation without a loop containing both.
use super::js_prune::is_binding_or_write;
use super::js_roles::{role, Role};
use super::owner_labels::{Labels, BULK_MIN};
use crate::ast::{JsBindingCache, ParsedFile};
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{BindingKey, FlowEdge, VarLocation};
use crate::js_write_census::{tables::Tables, walk::is_callable};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;
use std::ops::Range;
use tree_sitter::Node;

#[cfg(test)]
thread_local! {
    static DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(super) fn without_rule<T>(run: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            DISABLED.with(|disabled| disabled.set(self.0));
        }
    }
    let _reset = Reset(DISABLED.with(|disabled| disabled.replace(true)));
    run()
}

// Bounds apply before deleting any pair. The file budget also bounds repeated
// walks of a nested owner through its enclosing owners.
const MAX_OWNER_NODES: usize = 50_000;
const MAX_FILE_PROOF_NODES: usize = 500_000;
const MAX_PROOF_DEPTH: usize = 128;
const MAX_LINE_OCCURRENCES: usize = 256;
const MAX_OWNER_EDGES: usize = 1_000_000;
const FALLBACK_LABEL: FlowConfidence = FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);

type Binding<'a> = (Node<'a>, Node<'a>);
type DefinitionKey<'a> = (&'a str, &'a str, usize, &'a crate::access_path::AccessPath);

pub(super) struct FileFacts<'a> {
    lexical_hazard: Option<bool>,
    bindings: JsBindingCache<'a>,
    owner_clear: HashMap<usize, bool>,
    remaining_nodes: usize,
}

impl Default for FileFacts<'_> {
    fn default() -> Self {
        Self {
            lexical_hazard: None,
            bindings: JsBindingCache::for_arg_follow(),
            owner_clear: HashMap::new(),
            remaining_nodes: MAX_FILE_PROOF_NODES,
        }
    }
}

struct WriteLine<'a> {
    owner: Node<'a>,
    binding: Binding<'a>,
    stores: Vec<Node<'a>>,
    first_statement_line: usize,
    loop_range: Option<Range<usize>>,
}

impl WriteLine<'_> {
    fn contains_store(&self, loc: &VarLocation) -> bool {
        self.stores
            .binary_search_by_key(&(loc.start_byte, loc.end_byte), |node| {
                (node.start_byte(), node.end_byte())
            })
            .is_ok()
    }
}

struct ReadLine<'a> {
    owner: Node<'a>,
    binding: Binding<'a>,
    has_read: bool,
    plain_anchor: bool,
}

impl<'a> FileFacts<'a> {
    pub(super) fn prune(
        &mut self,
        parsed: &'a ParsedFile,
        owner: Node<'a>,
        edges: &mut Vec<FlowEdge>,
        start: usize,
        defs: &BTreeMap<BindingKey, Vec<VarLocation>>,
        labels: &mut Labels,
    ) -> usize {
        #[cfg(test)]
        if DISABLED.with(|disabled| disabled.get()) {
            return 0;
        }
        let nodes = owner.descendant_count();
        if owner.has_error()
            || nodes > MAX_OWNER_NODES.min(self.remaining_nodes)
            || edges.len() - start > MAX_OWNER_EDGES
        {
            return 0;
        }

        let edge_count = edges.len() - start;
        // Scan the file's labels only when the current owner is large enough
        // to pay for the scan. Small owners use individual label lookups.
        let bulk = edge_count >= BULK_MIN && labels.len() <= edge_count.saturating_mul(2);
        let mut fallback_labels = None;
        let mut occurrences = None;
        let mut definitions = HashMap::<DefinitionKey<'_>, _>::new();
        let mut writes = HashMap::new();
        let mut reads = HashMap::new();
        let mut decisions = HashMap::new();
        for edge in edges[start..].iter().filter(|e| backward_name(e)) {
            let pair = (&edge.from, &edge.to);
            let fallback = if bulk {
                fallback_labels
                    .get_or_insert_with(|| {
                        labels
                            .iter()
                            .filter(|((from, to), label)| {
                                from.line > to.line && **label == FALLBACK_LABEL
                            })
                            .map(|((from, to), _)| (from, to))
                            .collect::<HashSet<_>>()
                    })
                    .contains(&pair)
            } else {
                labels.get(&(edge.from.clone(), edge.to.clone())) == Some(&FALLBACK_LABEL)
            };
            if !fallback {
                continue;
            }
            if occurrences.is_none() {
                if *self
                    .lexical_hazard
                    .get_or_insert_with(|| lexical_hazard(parsed))
                {
                    return 0;
                }
                self.remaining_nodes -= nodes;
                let Some(names) = occurrences_in(parsed, owner) else {
                    return 0;
                };
                occurrences = Some(names);
            }
            let names = occurrences.as_ref().unwrap();
            // A legacy edge key has no byte offsets. Every copy must pass
            // the span checks, even after the two line proofs are cached.
            let drop = decisions.entry(pair).or_insert(true);
            if !*drop {
                continue;
            }
            *drop = (|| {
                let (from, to) = (&edge.from, &edge.to);
                let name = from.var_name();
                let key = (
                    from.file.as_str(),
                    from.function.as_str(),
                    from.function_start_line,
                    &from.path,
                );
                let write = writes
                    .entry((key, from.line))
                    .or_insert_with(|| {
                        let by_line = definitions.entry(key).or_insert_with(|| {
                            let key = (key.0.to_owned(), key.1.to_owned(), key.2, key.3.clone());
                            let mut by_line = HashMap::<_, Vec<_>>::new();
                            for loc in defs.get(&key).into_iter().flatten() {
                                by_line.entry(loc.line).or_default().push(loc);
                            }
                            by_line
                        });
                        let write = self.write_line(
                            parsed,
                            names.get(&(name, from.line))?,
                            name,
                            from.line,
                        )?;
                        by_line
                            .get(&from.line)?
                            .iter()
                            .all(|loc| write.contains_store(loc))
                            .then_some(write)
                    })
                    .as_ref()?;
                if write.first_statement_line <= to.line || !write.contains_store(from) {
                    return None;
                }
                let tokens = names.get(&(name, to.line))?;
                let read = reads
                    .entry((name, to.line))
                    .or_insert_with(|| self.read_line(parsed, tokens, name, owner))
                    .as_ref()?;
                let zero_width = to.start_byte == to.end_byte;
                if read.owner != write.owner
                    || read.binding != write.binding
                    || !(read.has_read || read.plain_anchor && zero_width)
                    || (!zero_width && !contains_token(tokens, to.start_byte..to.end_byte))
                    || write
                        .loop_range
                        .clone()
                        .is_some_and(|range| contains_token(tokens, range))
                {
                    return None;
                }
                Some(())
            })()
            .is_some();
        }

        if decisions.is_empty() {
            return 0;
        }
        drop(fallback_labels);
        let mut remove = edges[start..]
            .iter()
            .map(|edge| {
                edge.from.line > edge.to.line
                    && decisions.get(&(&edge.from, &edge.to)) == Some(&true)
            })
            .collect::<Vec<_>>()
            .into_iter();
        let bulk_remove = bulk && decisions.len() >= BULK_MIN;
        if bulk_remove {
            labels.retain(|(from, to), _| decisions.get(&(from, to)) != Some(&true));
        }
        drop((decisions, writes, reads, definitions));
        let mut removed = 0;
        edges
            .extract_if(start.., |_| remove.next() == Some(true))
            .for_each(|edge| {
                if !bulk_remove {
                    labels.remove(&(edge.from, edge.to));
                }
                removed += 1;
            });
        removed
    }

    fn write_line(
        &mut self,
        parsed: &'a ParsedFile,
        tokens: &[Node<'a>],
        name: &str,
        write_line: usize,
    ) -> Option<WriteLine<'a>> {
        if tokens.len() > MAX_LINE_OCCURRENCES {
            return None;
        }
        let mut stores = tokens
            .iter()
            .copied()
            .filter(|&node| is_binding_or_write(node));
        let first = stores.next()?;
        let statement = plain_statement(first)?;
        let owner = direct_owner(statement)?;
        if !*self.owner_clear.entry(owner.id()).or_insert_with(|| {
            !owner.has_error()
                && !super::js_prune::owner_has_dynamic_scope(parsed, owner)
                && !descendants(owner).any(|n| n.kind() == "debugger_statement")
        }) {
            return None;
        }
        let binding = self.local_binding(parsed, first, name, owner)?;
        let mut proof = WriteLine {
            owner,
            binding,
            stores: vec![first],
            first_statement_line: line(statement),
            loop_range: enclosing_loop(statement, owner, write_line),
        };
        for store in stores {
            let statement = plain_statement(store)?;
            if direct_owner(statement) != Some(owner)
                || parsed.js_ts_site_declaration(store, name, &mut self.bindings) != Some(binding)
            {
                return None;
            }
            proof.stores.push(store);
            proof.first_statement_line = proof.first_statement_line.min(line(statement));
            if let Some(range) = enclosing_loop(statement, owner, write_line) {
                // Every such loop crosses the start of the write line, so
                // they are nested. The outermost subsumes the others.
                if proof
                    .loop_range
                    .as_ref()
                    .is_none_or(|outer| range.start < outer.start)
                {
                    proof.loop_range = Some(range);
                }
            }
        }
        Some(proof)
    }

    fn read_line(
        &mut self,
        parsed: &'a ParsedFile,
        tokens: &[Node<'a>],
        name: &str,
        reported: Node<'a>,
    ) -> Option<ReadLine<'a>> {
        if tokens.len() > MAX_LINE_OCCURRENCES {
            return None;
        }
        let first = *tokens.first()?;
        let owner = direct_owner(first)?;
        let binding = self.local_binding(parsed, first, name, owner)?;
        if !tokens[1..].iter().copied().all(|read| {
            direct_owner(read) == Some(owner)
                && parsed.js_ts_site_declaration(read, name, &mut self.bindings) == Some(binding)
        }) {
            return None;
        }
        let has_read = tokens
            .iter()
            .copied()
            .any(|read| role(parsed, read, owner) == Role::Read);
        // An enclosing producer can emit a zero-width use on a nested write.
        let plain_anchor = reported != owner
            && tokens
                .iter()
                .copied()
                .all(|node| plain_statement(node).is_some());
        Some(ReadLine {
            owner,
            binding,
            has_read,
            plain_anchor,
        })
    }

    fn local_binding(
        &mut self,
        parsed: &'a ParsedFile,
        site: Node<'a>,
        name: &str,
        owner: Node<'a>,
    ) -> Option<Binding<'a>> {
        let (scope, declaration) = parsed.js_ts_site_declaration(site, name, &mut self.bindings)?;
        (contains(owner, scope)
            && matches!(
                declaration.kind(),
                "variable_declarator" | "formal_parameters" | "identifier"
            )
            && !std::iter::successors(declaration.parent(), Node::parent)
                .take_while(|&node| node != owner)
                .any(|node| node.kind() == "ambient_declaration"))
        .then_some((scope, declaration))
    }
}

fn lexical_hazard(parsed: &ParsedFile) -> bool {
    let source = &parsed.source;
    let mut line_start = 0;
    let mut scanned = 0;
    source.contains("<!--")
        || source.contains(['\u{2028}', '\u{2029}'])
        || (source.contains('\r')
            && source
                .as_bytes()
                .split_inclusive(|&b| b == b'\n')
                .any(|line| super::line_without_bare_cr(line).is_none()))
        || source.match_indices("-->").any(|(at, marker)| {
            if let Some(newline) = source[scanned..at].rfind('\n') {
                line_start = scanned + newline + 1;
            }
            scanned = at + marker.len();
            html_close_prefix(parsed, line_start, at)
        })
}

fn html_close_prefix(parsed: &ParsedFile, line_start: usize, at: usize) -> bool {
    let source = &parsed.source;
    let root = parsed.tree.root_node();
    let mut end = at;
    loop {
        let prefix = source[line_start..end]
            .trim_end_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        if prefix.is_empty() {
            return !root
                .descendant_for_byte_range(at, at + 3)
                .is_some_and(|node| matches!(node.kind(), "string_fragment" | "comment"));
        }
        if !prefix.ends_with("*/") {
            return false;
        }
        end = line_start + prefix.len();
        let Some(comment) = root.descendant_for_byte_range(end - 2, end).filter(|node| {
            node.kind() == "comment"
                && node.end_byte() == end
                && parsed.node_text(node).starts_with("/*")
        }) else {
            return false;
        };
        end = comment.start_byte().max(line_start);
    }
}

fn backward_name(edge: &FlowEdge) -> bool {
    edge.to.line < edge.from.line && edge.from.path.is_simple() && edge.from.path == edge.to.path
}

fn descendants(root: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut pending = vec![root];
    std::iter::from_fn(move || {
        let node = pending.pop()?;
        pending.extend(node.named_children(&mut node.walk()));
        Some(node)
    })
}

type Occurrences<'a> = HashMap<(&'a str, usize), Vec<Node<'a>>>;

fn occurrences_in<'a>(parsed: &'a ParsedFile, owner: Node<'a>) -> Option<Occurrences<'a>> {
    let tables = Tables::shared();
    let mut names = Occurrences::new();
    let mut cursor = owner.walk();
    loop {
        if cursor.depth() > MAX_PROOF_DEPTH as u32 {
            return None;
        }
        let node = cursor.node();
        if node.child_count() == 0 && node.is_named() && tables.is_name_token(node.kind()) {
            names
                .entry((parsed.node_text(&node), line(node)))
                .or_default()
                .push(node);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return Some(names);
            }
        }
    }
}

fn contains_token(tokens: &[Node<'_>], range: Range<usize>) -> bool {
    let index = tokens.partition_point(|node| node.start_byte() < range.start);
    tokens
        .get(index)
        .is_some_and(|node| node.end_byte() <= range.end)
}

fn direct_owner(mut node: Node<'_>) -> Option<Node<'_>> {
    let tables = Tables::shared();
    while let Some(parent) = node.parent() {
        if is_callable(tables, parent.kind()) {
            return (parent.child_by_field_name("body") == Some(node)).then_some(parent);
        }
        if matches!(
            parent.kind(),
            "class_body"
                | "class_heritage"
                | "class_static_block"
                | "public_field_definition"
                | "field_definition"
                | "decorator"
                | "internal_module"
                | "module"
                | "enum_body"
                | "ambient_declaration"
        ) {
            return None;
        }
        node = parent;
    }
    None
}

fn line(node: Node<'_>) -> usize {
    node.start_position().row + 1
}

fn contains(outer: Node<'_>, inner: Node<'_>) -> bool {
    outer.start_byte() <= inner.start_byte() && inner.end_byte() <= outer.end_byte()
}

fn plain_statement(node: Node<'_>) -> Option<Node<'_>> {
    let parent = node.parent()?;
    let stmt = parent.parent()?;
    let plain = match parent.kind() {
        "assignment_expression" => {
            parent.child_by_field_name("left") == Some(node)
                && stmt.kind() == "expression_statement"
                && !parent
                    .children(&mut parent.walk())
                    .any(|token| token.kind() == "using")
        }
        "variable_declarator" => {
            parent.child_by_field_name("name") == Some(node)
                && parent.child_by_field_name("value").is_some()
                && matches!(stmt.kind(), "lexical_declaration" | "variable_declaration")
                && stmt.parent().is_some_and(super::js_prune::is_region)
        }
        _ => false,
    };
    (node.kind() == "identifier" && plain).then_some(stmt)
}

fn enclosing_loop(write: Node<'_>, owner: Node<'_>, write_line: usize) -> Option<Range<usize>> {
    std::iter::successors(write.parent(), Node::parent)
        .take_while(|&node| node != owner)
        .filter(|&node| {
            line(node) < write_line
                && matches!(
                    node.kind(),
                    "for_statement" | "for_in_statement" | "while_statement" | "do_statement"
                )
        })
        .last()
        .map(|node| node.byte_range())
}
