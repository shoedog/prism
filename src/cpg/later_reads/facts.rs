//! Index same-name reads and overlapping writes once per enclosing declaration.

use crate::ast::go::qualifier_scope::{GoBinding, GoBindingKind, GoFileBindings};
use crate::ast::python::read_roles::reads_name;
use crate::ast::ParsedFile;
use crate::cpg::walk_proofs::syntax::ancestors;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use tree_sitter::Node;

mod exits;
use exits::ExitFacts;

pub(super) struct Facts<'a> {
    parsed: &'a ParsedFile,
    scopes: BTreeMap<usize, Scope<'a>>,
    go: GoFileBindings<'a>,
    pointer_receivers: BTreeSet<usize>,
    builtin_panic: bool,
}

struct Scope<'a> {
    identifiers: BTreeMap<&'a str, Vec<Node<'a>>>,
    names: BTreeMap<&'a str, BTreeMap<usize, ReadRow>>,
    transfers: Transfers,
}

#[derive(Default)]
struct Transfers {
    labels: BTreeSet<usize>,
    exits: BTreeSet<(usize, usize)>,
}

#[derive(Default)]
struct Writes {
    sites: BTreeSet<usize>,
    escaped: BTreeSet<usize>,
    reassigned: BTreeSet<usize>,
}

struct ReadRow {
    first: (usize, usize),
    later: BTreeSet<usize>,
    mixed_origins: bool,
}

impl<'a> Facts<'a> {
    pub(super) fn new(
        parsed: &'a ParsedFile,
        pointer_receivers: BTreeSet<usize>,
        builtin_panic: bool,
    ) -> Self {
        Self {
            parsed,
            scopes: BTreeMap::new(),
            go: GoFileBindings::new(parsed),
            pointer_receivers,
            builtin_panic,
        }
    }

    pub(super) fn stable(
        &mut self,
        name: &'a str,
        first: (usize, usize),
        actual: Node<'a>,
    ) -> Option<bool> {
        let callable = owner(actual)?;
        let parsed = self.parsed;
        if callable.has_error()
            || parsed.language == Language::Python && parsed.python_file_hidden_hazard()
        {
            return None;
        }
        // For a literal, captured names may be written outside the literal on the same row.
        let scope = if callable.kind() == "func_literal" {
            ancestors(Some(callable))
                .take_while(|node| node.kind() != "source_file")
                .last()
                .unwrap_or(callable)
        } else {
            callable
        };
        let facts = self
            .scopes
            .entry(scope.id())
            .or_insert_with(|| Scope::new(parsed, scope, &mut self.go, self.builtin_panic));
        let rows = facts.names.entry(name).or_insert_with(|| {
            let sites = facts.identifiers.remove(name).unwrap_or_default();
            read_rows(
                parsed,
                &mut self.go,
                &self.pointer_receivers,
                &facts.transfers,
                name,
                sites,
            )
        });
        rows.get(&(actual.start_position().row + 1))
            .filter(|row| row.first == first && row.later.contains(&actual.start_byte()))
            .map(|row| row.mixed_origins)
    }
}

fn read_rows<'a>(
    parsed: &'a ParsedFile,
    go: &mut GoFileBindings<'a>,
    pointer_receivers: &BTreeSet<usize>,
    transfers: &Transfers,
    name: &str,
    sites: Vec<Node<'a>>,
) -> BTreeMap<usize, ReadRow> {
    let python = parsed.language == Language::Python;
    let mut recorded = BTreeSet::new();
    let mut write_rows = Vec::new();
    let mut writes = Writes::default();
    let mut reads = BTreeMap::<_, Vec<_>>::new();
    for site in sites {
        let mut read = !python || reads_name(site);
        let mut record = |statement: Node<'a>| {
            writes.sites.insert(site.start_byte());
            if recorded.insert(statement.id()) {
                write_rows.extend(statement_rows(parsed, statement));
            }
        };
        if python {
            if site.parent().is_some_and(|parent| {
                matches!(parent.kind(), "global_statement" | "nonlocal_statement")
            }) {
                return BTreeMap::new();
            }
            py_writes(parsed, site, read, record);
        } else {
            let target = projected_target(site);
            if pointer_receivers.contains(&site.start_byte()) {
                enclosing_statements(site.parent()).for_each(&mut record);
            }
            if crate::data_flow::is_plain_write_site(target) {
                if go_entry_write(target) {
                    // These writes run at entry to the body. An interval spanning
                    // the header still sees the write, even on one physical row.
                    read = false;
                } else {
                    enclosing_statements(target.parent()).for_each(&mut record);
                }
                if go_reassignment(target) {
                    if let Some(decl) = go_binding(go, name, site).decl {
                        writes.reassigned.insert(decl.start);
                        if owner(site)
                            .is_some_and(|scope| !scope.byte_range().contains(&decl.start))
                        {
                            writes.escaped.insert(decl.start);
                        }
                    }
                }
            }
            if let Some(address) = go_address(site) {
                enclosing_statements(Some(address)).for_each(&mut record);
                if let Some(decl) = go_binding(go, name, site).decl {
                    writes.escaped.insert(decl.start);
                }
            }
            if !read {
                writes.sites.insert(site.start_byte());
            }
        }
        if read {
            reads
                .entry(site.start_position().row + 1)
                .or_default()
                .push(site);
        }
    }
    write_rows.sort_unstable_by_key(|rows| *rows.start());
    let mut write_rows = write_rows.into_iter().peekable();
    let mut blocked_through = 0;
    let mut accepted = BTreeMap::new();
    for (line, reads) in reads {
        while write_rows.peek().is_some_and(|rows| *rows.start() <= line) {
            blocked_through = blocked_through.max(*write_rows.next().unwrap().end());
        }
        if line > blocked_through && reads.len() > 1 {
            if let Some(row) = read_row(parsed, go, transfers, &writes, name, &reads) {
                accepted.insert(line, row);
            }
        }
    }
    accepted
}

fn read_row<'a>(
    parsed: &'a ParsedFile,
    go: &mut GoFileBindings<'a>,
    transfers: &Transfers,
    writes: &Writes,
    name: &str,
    reads: &[Node<'a>],
) -> Option<ReadRow> {
    let (&first, rest) = reads.split_first()?;
    let callable = owner(first)?;
    let literal = callable.kind() == "func_literal";
    let python = parsed.language == Language::Python;
    let mut binding = None;
    let mut row = ReadRow {
        first: (first.start_byte(), first.end_byte()),
        later: BTreeSet::new(),
        mixed_origins: false,
    };
    for &site in reads {
        if owner(site) != Some(callable) {
            if site.start_byte() > first.start_byte()
                && (literal
                    || !python
                        && owner(site).is_some()
                        && binding.as_ref().is_some_and(|prior: &GoBinding| {
                            let other = go_binding(go, name, site);
                            other.is_local() && other.decl != prior.decl
                        }))
            {
                row.mixed_origins = true;
                continue;
            }
            return None;
        }
        if python {
            row.mixed_origins |= projected_target(site) != site
                || ancestors(site.parent())
                    .take_while(|n| *n != callable)
                    .any(|n| {
                        matches!(
                            n.kind(),
                            "list_comprehension" | "set_comprehension" | "dictionary_comprehension"
                        )
                    });
            if parsed.python_bound_between(site, callable, name)
                || ancestors(site.parent())
                    .take_while(|n| *n != callable)
                    .any(|n| matches!(n.kind(), "generator_expression" | "type_alias_statement"))
            {
                return None;
            }
        } else {
            row.mixed_origins |= crate::data_flow::is_storage_access(site);
            let current = go_binding(go, name, site);
            let decl = current.decl.as_ref()?.start;
            if !current.is_local()
                || writes.escaped.contains(&decl)
                || (!callable.byte_range().contains(&decl) && writes.reassigned.contains(&decl))
                || binding.as_ref().is_some_and(|prior| prior != &current)
            {
                return None;
            }
            binding = Some(current);
        }
    }
    let first_entries: BTreeMap<_, _> = ancestors(Some(first))
        .take_while(|node| *node != callable)
        .filter_map(|node| Some((node.parent()?.id(), node)))
        .collect();
    row.later.extend(
        rest.iter()
            .copied()
            .filter(|&site| {
                owner(site) == Some(callable)
                    && transfers.same_entry(first, site, &first_entries, &writes.sites)
            })
            .map(|site| site.start_byte()),
    );
    Some(row)
}

fn go_binding<'a>(go: &mut GoFileBindings<'a>, name: &str, site: Node<'a>) -> GoBinding {
    let mut path: Vec<_> = ancestors(Some(site)).collect();
    path.reverse();
    go.binding(name, site.start_byte(), &path)
}

impl Transfers {
    fn same_entry(
        &self,
        first: Node<'_>,
        later: Node<'_>,
        first_entries: &BTreeMap<usize, Node<'_>>,
        writes: &BTreeSet<usize>,
    ) -> bool {
        if self
            .labels
            .range(first.end_byte()..later.start_byte())
            .next()
            .is_some()
        {
            return false;
        }
        let mut child = later;
        while let Some(parent) = child.parent() {
            if parent.byte_range().contains(&first.start_byte()) {
                let entry = first_entries.get(&parent.id()).copied();
                let span = if let Some(entry) = entry.filter(|_| is_block(parent)) {
                    if self
                        .exits
                        .range((parent.id(), first.end_byte())..=(parent.id(), child.start_byte()))
                        .next()
                        .is_some()
                    {
                        return false;
                    }
                    entry.start_byte()..child.end_byte()
                } else if parent.kind() == "for_clause" {
                    // A Go post statement can observe writes by any iteration.
                    parent.parent().unwrap_or(parent).byte_range()
                } else {
                    // Sibling arms share dispatch, not a statement list. An exit
                    // in one arm cannot cut off another arm. Keep the common
                    // region's write check, including writes before fallthrough.
                    parent.byte_range()
                };
                return writes.range(span).next().is_none();
            }
            child = parent;
        }
        false
    }
}

fn is_block(node: Node<'_>) -> bool {
    matches!(node.kind(), "block" | "statement_list")
}

fn owner(node: Node<'_>) -> Option<Node<'_>> {
    ancestors(node.parent())
        .find(|n| {
            matches!(
                n.kind(),
                "function_definition"
                    | "function_declaration"
                    | "method_declaration"
                    | "func_literal"
                    | "lambda"
                    | "class_definition"
            )
        })
        .filter(|n| {
            !matches!(n.kind(), "lambda" | "class_definition")
                && n.child_by_field_name("body")
                    .is_some_and(|body| body.byte_range().contains(&node.start_byte()))
        })
}

impl<'a> Scope<'a> {
    fn new(
        parsed: &'a ParsedFile,
        owner: Node<'a>,
        go: &mut GoFileBindings<'a>,
        builtin_panic: bool,
    ) -> Self {
        let mut scope = Self {
            identifiers: BTreeMap::new(),
            names: BTreeMap::new(),
            transfers: Transfers::default(),
        };
        let mut pending = vec![owner];
        let mut go_exit_candidates = Vec::new();
        let mut break_targets = BTreeSet::new();
        while let Some(node) = pending.pop() {
            match node.kind() {
                "identifier" => {
                    scope
                        .identifiers
                        .entry(parsed.node_text(&node))
                        .or_default()
                        .push(node);
                }
                "labeled_statement" => {
                    scope.transfers.labels.insert(node.start_byte());
                }
                "break_statement" if parsed.language == Language::Go => {
                    if let Some(target) = self::owner(node).and_then(|callable| {
                        crate::cfg::go_jump_construct(node, callable, parsed, false)
                    }) {
                        break_targets.insert(target.id());
                    }
                }
                "return_statement"
                | "raise_statement"
                | "goto_statement"
                | "break_statement"
                | "continue_statement"
                | "fallthrough_statement"
                    if parsed.language == Language::Python =>
                {
                    let block = ancestors(node.parent())
                        .find(|parent| parent.kind() != "labeled_statement");
                    if let Some(block) = block.filter(|node| is_block(*node)) {
                        scope.transfers.exits.insert((block.id(), node.end_byte()));
                    }
                }
                _ => {}
            }
            let mut cursor = node.walk();
            let children: Vec<_> = node.named_children(&mut cursor).collect();
            if node.kind() == "statement_list" && parsed.language == Language::Go {
                // Only an exit sharing a row with a successor can separate two
                // same-row reads. Index each such statement once per owner.
                go_exit_candidates.extend(children.windows(2).filter_map(|pair| {
                    let statement = pair[0];
                    (statement.end_position().row == pair[1].start_position().row)
                        .then_some((node.id(), statement))
                }));
            }
            pending.extend(children.into_iter().rev());
        }
        let mut exits = ExitFacts::new(&break_targets, |callee| {
            builtin_panic
                && parsed.node_text(&callee) == "panic"
                // A default import is usable only as a qualifier, never as a
                // bare callee. A local or package declaration can be called.
                && matches!(
                    go_binding(go, "panic", callee).kind,
                    GoBindingKind::Unresolved | GoBindingKind::ImportDefault(_)
                )
        });
        scope
            .transfers
            .exits
            .extend(go_exit_candidates.into_iter().filter_map(|(block, stmt)| {
                exits
                    .never_completes(stmt)
                    .then_some((block, stmt.end_byte()))
            }));
        scope
    }
}

fn statement_rows(parsed: &ParsedFile, node: Node<'_>) -> Option<RangeInclusive<usize>> {
    // Use the header's end byte for a compound statement, excluding its suite.
    let mut cursor = node.walk();
    let body = node.named_children(&mut cursor).find(|child| {
        matches!(
            child.kind(),
            "block"
                | "statement_list"
                | "expression_case"
                | "type_case"
                | "default_case"
                | "communication_case"
        )
    });
    let end = body
        .and_then(|body| body.prev_sibling())
        .map_or_else(|| node.end_byte(), |header| header.end_byte());
    (node.start_byte() < end).then(|| node.start_position().row + 1..=parsed.line_for_byte(end - 1))
}

fn go_entry_write(target: Node<'_>) -> bool {
    let Some(parent) = target.parent() else {
        return false;
    };
    match parent.kind() {
        "parameter_declaration" | "variadic_parameter_declaration" => parent
            .parent()
            .and_then(|list| list.parent())
            .is_some_and(|callable| callable.kind() == "func_literal"),
        "expression_list" => parent
            .parent()
            .is_some_and(|stmt| stmt.kind() == "receive_statement"),
        _ => false,
    }
}

// The bare read inherits field contributions too. A direct projected write
// can change those contributions even when the binding itself is unchanged.
fn projected_target(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node.parent() {
        let field = match parent.kind() {
            "parenthesized_expression" => None,
            "attribute" => Some("object"),
            "subscript" => Some("value"),
            "selector_expression" | "index_expression" => Some("operand"),
            "unary_expression"
                if parent
                    .child_by_field_name("operator")
                    .is_some_and(|op| op.kind() == "*") =>
            {
                Some("operand")
            }
            _ => break,
        };
        if field.is_some_and(|field| parent.child_by_field_name(field) != Some(node)) {
            break;
        }
        node = parent;
    }
    node
}

// A write through the receiver can change projected definitions, including when
// the caller passes a value and Go implicitly takes its address.
pub(super) fn writes_pointer_receiver(parsed: &ParsedFile, method: Node<'_>) -> bool {
    let Some((receiver, body)) = (|| {
        let params = method.child_by_field_name("receiver")?;
        let mut cursor = params.walk();
        let receiver = params
            .named_children(&mut cursor)
            .find(|node| node.kind() == "parameter_declaration")?;
        if receiver.child_by_field_name("type")?.kind() != "pointer_type" {
            return None;
        }
        Some((
            receiver.child_by_field_name("name")?,
            method.child_by_field_name("body")?,
        ))
    })() else {
        return false;
    };
    let name = parsed.node_text(&receiver);
    let mut pending = vec![body];
    while let Some(node) = pending.pop() {
        if node.kind() == "identifier" && parsed.node_text(&node) == name {
            let target = projected_target(node);
            if target != node && crate::data_flow::is_plain_write_site(target) {
                return true;
            }
        }
        pending.extend(node.named_children(&mut node.walk()));
    }
    false
}

fn py_writes<'a>(parsed: &ParsedFile, node: Node<'a>, read: bool, record: impl FnMut(Node<'a>)) {
    if node.parent().is_some_and(|parent| {
        (parent.kind() == "keyword_argument" && parent.child_by_field_name("name") == Some(node))
            || (parent.kind() == "attribute"
                && parent.child_by_field_name("attribute") == Some(node))
    }) {
        return;
    }
    if read {
        let target = projected_target(node);
        let holder = ancestors(target.parent()).find(|n| {
            !matches!(
                n.kind(),
                "tuple"
                    | "list"
                    | "tuple_pattern"
                    | "list_pattern"
                    | "pattern_list"
                    | "expression_list"
                    | "list_splat"
                    | "list_splat_pattern"
            )
        });
        let writes = holder.is_some_and(|n| match n.kind() {
            "assignment" | "augmented_assignment" | "for_statement" | "for_in_clause" => n
                .child_by_field_name("left")
                .is_some_and(|left| left.byte_range().contains(&target.start_byte())),
            "as_pattern_target" | "delete_statement" => true,
            "argument_list" => {
                n.parent()
                    .and_then(|call| call.child_by_field_name("function"))
                    .is_some_and(|callee| {
                        matches!(parsed.node_text(&callee), "setattr" | "delattr")
                    })
                    && n.named_children(&mut n.walk())
                        .find(|child| !child.is_extra())
                        == Some(target)
            }
            _ => false,
        });
        if !writes {
            return;
        }
    }
    ancestors(node.parent())
        .take_while(|parent| !matches!(parent.kind(), "block" | "module"))
        .filter(|parent| {
            matches!(
                parent.kind(),
                "expression_statement"
                    | "return_statement"
                    | "assert_statement"
                    | "raise_statement"
                    | "if_statement"
                    | "elif_clause"
                    | "while_statement"
                    | "match_statement"
                    | "for_statement"
                    | "with_statement"
                    | "delete_statement"
                    | "import_statement"
                    | "import_from_statement"
                    | "case_clause"
                    | "except_clause"
                    | "except_group_clause"
                    | "function_definition"
                    | "class_definition"
                    | "global_statement"
                    | "nonlocal_statement"
                    | "type_alias_statement"
            )
        })
        .for_each(record);
}

fn go_reassignment(target: Node<'_>) -> bool {
    let Some(statement) = target.parent().and_then(|node| {
        if node.kind() == "expression_list" {
            node.parent()
        } else {
            Some(node)
        }
    }) else {
        return false;
    };
    match statement.kind() {
        "assignment_statement" | "inc_statement" | "dec_statement" => true,
        "range_clause" | "receive_statement" => statement
            .children(&mut statement.walk())
            .any(|child| child.kind() == "="),
        _ => false,
    }
}

fn go_address(mut node: Node<'_>) -> Option<Node<'_>> {
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "parenthesized_expression" => {}
            "selector_expression" | "index_expression" | "slice_expression" => {
                if parent.child_by_field_name("operand") != Some(node) {
                    break;
                }
            }
            "unary_expression" => match parent.child_by_field_name("operator")?.kind() {
                "&" => return Some(parent),
                "*" => {}
                _ => break,
            },
            _ => break,
        }
        node = parent;
    }
    None
}

fn enclosing_statements(node: Option<Node<'_>>) -> impl Iterator<Item = Node<'_>> {
    ancestors(node).take_while(|n| !matches!(n.kind(), "block" | "statement_list" | "source_file"))
}
