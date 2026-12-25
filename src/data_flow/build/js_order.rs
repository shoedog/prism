//! Rule O (#1219): a later plain write cannot reach an earlier direct local
//! read in the same activation without a loop containing both.
use super::js_roles::{role, Role};
use super::owner_labels::Labels;
use crate::ast::{JsBindingCache, ParsedFile};
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{BindingKey, FlowEdge, VarLocation};
use crate::js_write_census::{tables::Tables, walk::is_callable};
use std::collections::{BTreeMap, HashMap};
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

#[derive(Default)]
pub(super) struct FileFacts<'a> {
    lexical_hazard: Option<bool>,
    bindings: JsBindingCache<'a>,
    owner_clear: HashMap<usize, bool>,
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
        if owner.has_error() || !edges[start..].iter().any(backward_name) {
            return 0;
        }
        if *self
            .lexical_hazard
            .get_or_insert_with(|| lexical_hazard(&parsed.source))
        {
            return 0;
        }
        let mut occurrences = std::cell::OnceCell::new();
        let mut decisions = BTreeMap::new();
        for edge in edges[start..].iter().filter(|e| backward_name(e)) {
            if labels.get(&(edge.from.clone(), edge.to.clone()))
                != Some(&FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete))
            {
                continue;
            }
            // A legacy edge key has no byte offsets. Keep all its copies if
            // any occurrence fails the proof, even when their spans differ.
            let drop = decisions.entry(edge.clone()).or_insert(true);
            if *drop {
                *drop = self
                    .no_path(parsed, owner, edge, defs, &mut occurrences)
                    .is_some();
            }
        }
        let mut removed = 0;
        edges
            .extract_if(start.., |edge| decisions.get(edge) == Some(&true))
            .for_each(|edge| {
                labels.remove(&(edge.from, edge.to));
                removed += 1;
            });
        removed
    }

    fn no_path(
        &mut self,
        parsed: &'a ParsedFile,
        reported: Node<'a>,
        edge: &FlowEdge,
        defs: &BTreeMap<BindingKey, Vec<VarLocation>>,
        occurrences: &mut std::cell::OnceCell<Occurrences<'a>>,
    ) -> Option<()> {
        let from = &edge.from;
        let to = &edge.to;
        let name = from.var_name();
        let write = identifier(reported, from)?;
        let statement = plain_statement(write)?;
        let owner = direct_owner(statement)?;
        if line(statement) <= to.line || parsed.node_text(&write) != name {
            return None;
        }

        if !*self.owner_clear.entry(owner.id()).or_insert_with(|| {
            !owner.has_error()
                && !super::js_prune::owner_has_dynamic_scope(parsed, owner)
                && !descendants(owner).any(|n| n.kind() == "debugger_statement")
        }) {
            return None;
        }
        let binding = parsed.js_ts_site_declaration(write, name, &mut self.bindings)?;
        let (scope, declaration) = binding;
        if !contains(owner, scope)
            || !matches!(
                declaration.kind(),
                "variable_declarator"
                    | "formal_parameters"
                    | "required_parameter"
                    | "optional_parameter"
                    | "identifier"
            )
        {
            return None;
        }
        let names = occurrences.get_or_init(|| occurrences_in(parsed, reported));
        let reads = names.get(&(name, to.line))?;
        let has_read = reads
            .iter()
            .copied()
            .any(|read| role(parsed, read, owner) == Role::Read);
        // The enclosing producer can put a zero-width use on a nested write
        // that its own lexical pruning did not classify. That anchor can
        // otherwise carry a later value back into a local initializer.
        if !has_read
            && !(reported != owner
                && to.start_byte == to.end_byte
                && reads
                    .iter()
                    .copied()
                    .all(|node| plain_statement(node).is_some()))
        {
            return None;
        }
        if to.start_byte != to.end_byte
            && !reads
                .iter()
                .any(|read| to.start_byte <= read.start_byte() && read.end_byte() <= to.end_byte)
        {
            return None;
        }
        if !reads.iter().copied().all(|read| {
            direct_owner(read) == Some(owner)
                && parsed.js_ts_site_declaration(read, name, &mut self.bindings) == Some(binding)
        }) {
            return None;
        }

        // Later writes may share a producer line key. Check each registered
        // span as well as syntactic stores coalesced on that line.
        let key = (
            from.file.clone(),
            from.function.clone(),
            from.function_start_line,
            from.path.clone(),
        );
        let stores = defs
            .get(&key)?
            .iter()
            .filter(|loc| loc.line == from.line)
            .map(|loc| identifier(reported, loc));
        let syntax = names
            .get(&(name, from.line))?
            .iter()
            .copied()
            .filter(|&node| syntactic_store(node))
            .map(Some);
        for store in stores.chain(syntax).chain([Some(write)]) {
            let store = store?;
            let stmt = plain_statement(store)?;
            if line(stmt) <= to.line
                || direct_owner(stmt) != Some(owner)
                || parsed.js_ts_site_declaration(store, name, &mut self.bindings) != Some(binding)
                || shared_loop(stmt, owner, reads)
            {
                return None;
            }
        }
        Some(())
    }
}

fn lexical_hazard(source: &str) -> bool {
    source.contains("<!--")
        || source.contains("-->")
        || source.contains(['\u{2028}', '\u{2029}'])
        || (source.contains('\r')
            && source
                .as_bytes()
                .split_inclusive(|&b| b == b'\n')
                .any(|line| super::line_without_bare_cr(line).is_none()))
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

type Occurrences<'a> = BTreeMap<(&'a str, usize), Vec<Node<'a>>>;

fn occurrences_in<'a>(parsed: &'a ParsedFile, owner: Node<'a>) -> Occurrences<'a> {
    let tables = Tables::shared();
    let mut names = BTreeMap::<_, Vec<_>>::new();
    for node in descendants(owner) {
        if node.child_count() == 0 && tables.is_name_token(node.kind()) {
            names
                .entry((parsed.node_text(&node), line(node)))
                .or_default()
                .push(node);
        }
    }
    names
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

fn identifier<'a>(owner: Node<'a>, loc: &VarLocation) -> Option<Node<'a>> {
    owner
        .descendant_for_byte_range(loc.start_byte, loc.end_byte)
        .filter(|n| {
            n.kind() == "identifier"
                && n.start_byte() == loc.start_byte
                && n.end_byte() == loc.end_byte
        })
}

fn syntactic_store(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| match parent.kind() {
        "assignment_expression" | "augmented_assignment_expression" => {
            parent.child_by_field_name("left") == Some(node)
        }
        "variable_declarator" => parent.child_by_field_name("name") == Some(node),
        "update_expression" => true,
        _ => false,
    })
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

fn shared_loop(write: Node<'_>, owner: Node<'_>, reads: &[Node<'_>]) -> bool {
    std::iter::successors(write.parent(), Node::parent)
        .take_while(|&node| node != owner)
        .filter(|n| {
            matches!(
                n.kind(),
                "for_statement" | "for_in_statement" | "while_statement" | "do_statement"
            )
        })
        .any(|loop_node| reads.iter().any(|&read| contains(loop_node, read)))
}
