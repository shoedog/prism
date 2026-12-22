//! Go header-initializer write (#1089 slice A2), removal-only, `if` statements only.
//!
//! The producer pairs every def of a name with every other line that holds the name, so a def
//! above `if x = f(); x > 0 {` gets an edge into the header row although the initializer writes
//! `x` before the condition reads it. Rule D keeps that pair: the initializer's parent is the
//! `if_statement`, which is no region. This rule runs at rule D's slot, after D kept the pair, and
//! drops `(d, L)` for an identifier path `x` when the line certificate C(x, L) and the def
//! certificate P(d) both hold and name the same declaration.
//!
//! C(x, L), computed once per (name, row); anything unproven keeps the pair:
//! - G1: exactly one `if_statement` H whose initializer I holds an occurrence of `x` starts on
//!   row L; H is direct code of the owner, and its `if` keyword, I and its condition start and
//!   end on row L.
//! - G2: I is an `=` assignment and one direct child of its left list is the identifier `x`.
//! - G3: that target is the only identifier-like node spelled `x` inside I.
//! - G4: every identifier-like node spelled `x` on row L (`LexicalFacts::occurrences`, nested
//!   callables included) is the target or a direct `identifier` read in H's condition that is no
//!   storage access; at least one such read exists.
//! - G5: the owner holds no `goto` and no label (rule O's test: `OrderFacts::built` is `None`).
//! - B1: the target and every read resolve to one explicit declaration of the owner, and the
//!   name has no unclassified binding construct.
//! - B2: no identifier-like node spelled `x` lies inside a `func_literal`, a `defer` or a `go`
//!   statement of the owner.
//! - B3: `x` is not in the owner's address-taken set (`&x`, `&x.f`, `&x[i]`, `x[:]`).
//! - B4: no call whose callee is a selector chain rooted at `x` (`x.M()`, `x.a.M()`, `(x.M)()`)
//!   and no selector `x.M` naming a method declared in this file (a method value): a pointer
//!   receiver takes `&x` implicitly.
//! - NR: `x` is not a named result of the owner (a bare `return` on the row reads it).
//!
//! P(d), cached per raw def span with the declaration it binds: the span is an identifier whose
//! text is `x`, a plain write site in direct code bound to an explicit declaration, every def of
//! the path coalesced on its `DefSite.line` passes the same test and that line holds no storage
//! access through the name (rule O's `plain_def_binding`); it is not a split header or spec.
//!
//! `PRISM_GO_HEADER_INIT_TRACE=1` writes, once each, a `row` record per decided (name, row) with
//! `admitted` or the first failed condition, a `def` record per decided raw span, a `drop-raw`
//! record per dropped raw pair on the counted pass (each one adds 1 to `dfg_pruned_dominated`;
//! a span the producer visits twice gives two) and, once, a `drop-edge` record per materialized
//! edge (the coalesced def endpoint `dfg-stats --edges` prints, so two raw spans on one row give
//! one edge).
use super::lexical_prune::LexicalFacts;
use super::order_prune::{Built, OrderFacts};
use super::scope_prune::is_storage_access;
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::cpg::binding_facts::BindingId;
use crate::languages::Language;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use tree_sitter::Node;

type Verdict = Result<usize, &'static str>;

/// Owner-wide spellings the refusals read, built once and only for an owner with a candidate row.
#[derive(Default)]
struct OwnerScan {
    /// B2: spellings inside a function literal, a `defer` or a `go` statement.
    captured: BTreeSet<String>,
    /// B4: roots of a selector chain that is the callee of a call.
    call_rooted: BTreeSet<String>,
    /// B4: (root, field) of every selector chain rooted at an identifier.
    selectors: BTreeSet<(String, String)>,
    /// NR: the owner's named results.
    results: BTreeSet<String>,
}

pub(super) struct HeaderInit<'o, 'a> {
    parsed: &'a ParsedFile,
    owner: Node<'a>,
    order: &'o OrderFacts<'a>,
    enabled: bool,
    scan: OnceCell<OwnerScan>,
    methods: OnceCell<BTreeSet<String>>,
    rows: RefCell<HashMap<(String, usize), Verdict>>,
    defs: RefCell<HashMap<(usize, usize, String), Verdict>>,
    traced: RefCell<HashSet<String>>,
    /// The producer pass whose prune counters are kept: raw drop records come from it only.
    raw_pass: Cell<bool>,
}

impl<'o, 'a> HeaderInit<'o, 'a> {
    pub(super) fn new(parsed: &'a ParsedFile, owner: Node<'a>, order: &'o OrderFacts<'a>) -> Self {
        Self {
            parsed,
            owner,
            order,
            enabled: parsed.language == Language::Go && !owner.has_error() && enabled_for_test(),
            scan: OnceCell::new(),
            methods: OnceCell::new(),
            rows: RefCell::new(HashMap::new()),
            defs: RefCell::new(HashMap::new()),
            traced: RefCell::new(HashSet::new()),
            raw_pass: Cell::new(true),
        }
    }

    /// Set per producer pass: true on the pass whose prune counters are merged, so the raw
    /// records add up to the rise of `dfg_pruned_dominated` (duplicate lvalue spans included).
    pub(super) fn trace_raw(&self, stats_pass: bool) {
        self.raw_pass.set(stats_pass);
    }

    /// True when the raw pair (def span `start..end` of `path`, use row `row`) is dead by A2.
    pub(super) fn drops(
        &self,
        lexical: &LexicalFacts<'a>,
        path: &AccessPath,
        start: usize,
        end: usize,
        row: usize,
    ) -> bool {
        if !self.enabled || !path.fields.is_empty() {
            return false;
        }
        let Ok(declaration) = self.row_verdict(lexical, &path.base, row) else {
            return false;
        };
        let Some(built) = self.order.built() else {
            return false;
        };
        let def = self.def_verdict(built, path, start, end);
        match def {
            Ok(d) if d == declaration => {
                self.trace_drop(built, path, start, end, row);
                true
            }
            Ok(_) => {
                self.trace_once(format!(
                    "pair\t{}\t{}\t{start}\t{end}\t{row}\tdeclaration",
                    self.parsed.path, path.base
                ));
                false
            }
            Err(_) => false,
        }
    }

    fn row_verdict(&self, lexical: &LexicalFacts<'a>, name: &str, row: usize) -> Verdict {
        let key = (name.to_owned(), row);
        if let Some(found) = self.rows.borrow().get(&key) {
            return *found;
        }
        let verdict = self.line_certificate(lexical, name, row);
        self.trace_once(format!(
            "row\t{}\t{}\t{name}\t{row}\t{}",
            self.parsed.path,
            self.owner.start_position().row + 1,
            verdict.map_or_else(|c| c, |_| "admitted")
        ));
        self.rows.borrow_mut().insert(key, verdict);
        verdict
    }

    fn line_certificate(&self, lexical: &LexicalFacts<'a>, name: &str, row: usize) -> Verdict {
        let occurrences = lexical.occurrences_at(name, row);
        let on_row =
            |n: Node<'_>| n.start_position().row + 1 == row && n.end_position().row + 1 == row;
        // G1: the one `if` on the row whose initializer holds the name, one-line, direct.
        let mut heads: Vec<Node<'a>> = Vec::new();
        for node in occurrences {
            if let Some(head) = initializer_if(*node) {
                if head.start_position().row + 1 == row
                    && !heads.iter().any(|h| h.id() == head.id())
                {
                    heads.push(head);
                }
            }
        }
        let [head] = heads[..] else {
            return Err("G1");
        };
        let (Some(init), Some(condition)) = (
            head.child_by_field_name("initializer"),
            head.child_by_field_name("condition"),
        ) else {
            return Err("G1");
        };
        if lexical.nested_at(head.start_byte()) || !on_row(init) || !on_row(condition) {
            return Err("G1");
        }
        // G2: an `=` assignment with the bare name as one direct target.
        let target = (init.kind() == "assignment_statement"
            && init
                .child_by_field_name("operator")
                .is_some_and(|op| self.parsed.node_text(&op) == "="))
        .then(|| init.child_by_field_name("left"))
        .flatten()
        .filter(|left| left.kind() == "expression_list")
        .and_then(|left| {
            let mut cursor = left.walk();
            let found = left
                .named_children(&mut cursor)
                .filter(|c| !c.is_extra())
                .find(|c| c.kind() == "identifier" && self.parsed.node_text(c) == name);
            found
        });
        let Some(target) = target else {
            return Err("G2");
        };
        // G3: the target is the only spelling of the name inside the initializer.
        if occurrences
            .iter()
            .any(|n| within(*n, init) && n.id() != target.id())
        {
            return Err("G3");
        }
        // G4: every other spelling on the row is a direct plain read in H's condition.
        let mut reads = Vec::new();
        for node in occurrences {
            if node.id() == target.id() {
                continue;
            }
            let read = node.kind() == "identifier"
                && within(*node, condition)
                && !lexical.nested_at(node.start_byte())
                && !is_storage_access(*node);
            if !read {
                return Err("G4");
            }
            reads.push(*node);
        }
        if reads.is_empty() {
            return Err("G4");
        }
        // G5: no `goto` and no label (rule O's facts are `None` then).
        let Some(built) = self.order.built() else {
            return Err("G5");
        };
        // B1: one explicit declaration for the target and every read, a clean name.
        if !self.order.name_is_clean(&built.facts, name) {
            return Err("B1");
        }
        let BindingId::Declaration(declaration) = built.facts.binding_at(name, target.start_byte())
        else {
            return Err("B1");
        };
        if reads.iter().any(|r| {
            built.facts.binding_at(name, r.start_byte()) != BindingId::Declaration(declaration)
        }) {
            return Err("B1");
        }
        let scan = self.scan.get_or_init(|| self.scan_owner());
        if scan.captured.contains(name) {
            return Err("B2");
        }
        if built.address_taken.contains(name) {
            return Err("B3");
        }
        if scan.call_rooted.contains(name) || self.method_value_rooted(scan, name) {
            return Err("B4");
        }
        if scan.results.contains(name) {
            return Err("NR");
        }
        Ok(declaration)
    }

    fn method_value_rooted(&self, scan: &OwnerScan, name: &str) -> bool {
        let methods = self.methods.get_or_init(|| file_method_names(self.parsed));
        scan.selectors
            .iter()
            .any(|(root, field)| root == name && methods.contains(field))
    }

    fn def_verdict(
        &self,
        built: &Built<'a>,
        path: &AccessPath,
        start: usize,
        end: usize,
    ) -> Verdict {
        let key = (start, end, path.base.clone());
        if let Some(found) = self.defs.borrow().get(&key) {
            return *found;
        }
        let verdict = self.def_certificate(built, path, start, end);
        let line = self.def_line(built, path, start).unwrap_or(0);
        self.trace_once(format!(
            "def\t{}\t{}\t{line}\t{start}\t{end}\t{}",
            self.parsed.path,
            path.base,
            verdict.map_or_else(|c| c, |_| "admitted")
        ));
        self.defs.borrow_mut().insert(key, verdict);
        verdict
    }

    fn def_line(&self, built: &Built<'a>, path: &AccessPath, start: usize) -> Option<usize> {
        let index = *built.def_index.get(&(start, path.clone()))?;
        Some(self.order.defs()[index].line)
    }

    fn def_certificate(
        &self,
        built: &Built<'a>,
        path: &AccessPath,
        start: usize,
        end: usize,
    ) -> Verdict {
        let text = self
            .parsed
            .tree
            .root_node()
            .descendant_for_byte_range(start, end)
            .filter(|n| n.kind() == "identifier" && n.start_byte() == start && n.end_byte() == end)
            .is_some_and(|n| self.parsed.node_text(&n) == path.base);
        if !text {
            return Err("text");
        }
        if built.nested.iter().any(|(s, e)| *s <= start && end <= *e) {
            return Err("nested");
        }
        let Some(&index) = built.def_index.get(&(start, path.clone())) else {
            return Err("no-def");
        };
        let line = self.order.defs()[index].line;
        let Some(declaration) = self.order.plain_def_binding(built, path, start, end, line) else {
            return Err("plain");
        };
        if built.split.exempts(&built.facts, &path.base, index, start) {
            return Err("split");
        }
        Ok(declaration)
    }

    fn scan_owner(&self) -> OwnerScan {
        let mut scan = OwnerScan::default();
        if let Some(result) = self.owner.child_by_field_name("result") {
            let mut cursor = result.walk();
            for declaration in result.named_children(&mut cursor) {
                let mut names = declaration.walk();
                for n in declaration.children_by_field_name("name", &mut names) {
                    scan.results.insert(self.parsed.node_text(&n).to_owned());
                }
            }
        }
        let mut stack = vec![(self.owner, false)];
        while let Some((node, captured)) = stack.pop() {
            let captured = captured
                || matches!(
                    node.kind(),
                    "func_literal" | "defer_statement" | "go_statement"
                );
            if captured && self.parsed.language.is_identifier_node(node.kind()) {
                scan.captured
                    .insert(self.parsed.node_text(&node).to_owned());
            }
            if node.kind() == "selector_expression" {
                if let (Some(root), Some(field)) =
                    (selector_root(node), node.child_by_field_name("field"))
                {
                    scan.selectors.insert((
                        self.parsed.node_text(&root).to_owned(),
                        self.parsed.node_text(&field).to_owned(),
                    ));
                }
            }
            if node.kind() == "call_expression" {
                let callee = node.child_by_field_name("function").map(peel_parens);
                if let Some(root) = callee
                    .filter(|c| c.kind() == "selector_expression")
                    .and_then(selector_root)
                {
                    scan.call_rooted
                        .insert(self.parsed.node_text(&root).to_owned());
                }
            }
            let mut cursor = node.walk();
            stack.extend(node.named_children(&mut cursor).map(|c| (c, captured)));
        }
        scan
    }

    fn trace_drop(
        &self,
        built: &Built<'a>,
        path: &AccessPath,
        start: usize,
        end: usize,
        row: usize,
    ) {
        if !trace_enabled() {
            return;
        }
        let file = &self.parsed.path;
        let name = &path.base;
        let line = self.def_line(built, path, start).unwrap_or(0);
        // One record per call on the counted pass: the producer can visit one raw span twice
        // (duplicate lvalue spans), and each visit is counted, so each is traced.
        if self.raw_pass.get() {
            eprintln!("go-header-init\tdrop-raw\t{file}\t{name}\t{line}\t{start}\t{end}\t{row}");
        }
        // The materialized def endpoint: a formal is its own endpoint; a body def coalesces with
        // the first def of the path on its line (`def_locs_by_occurrence` keeps the first).
        let coalesced = if self.is_owner_formal(start) {
            start
        } else {
            self.order
                .defs()
                .iter()
                .filter(|d| {
                    !d.alias_derived
                        && d.path == *path
                        && d.line == line
                        && !self.is_owner_formal(d.start_byte)
                })
                .map(|d| d.start_byte)
                .min()
                .unwrap_or(start)
        };
        self.trace_once(format!(
            "drop-edge\t{file}\t{name}\t{line}\t{coalesced}\t{row}"
        ));
    }

    fn is_owner_formal(&self, byte: usize) -> bool {
        self.owner
            .child_by_field_name("parameters")
            .is_some_and(|p| p.start_byte() <= byte && byte < p.end_byte())
            || self
                .owner
                .child_by_field_name("receiver")
                .is_some_and(|p| p.start_byte() <= byte && byte < p.end_byte())
    }

    fn trace_once(&self, record: String) {
        if trace_enabled() && self.traced.borrow_mut().insert(record.clone()) {
            eprintln!("go-header-init\t{record}");
        }
    }
}

/// The `if_statement` whose `initializer` holds `node`, if any.
fn initializer_if(node: Node<'_>) -> Option<Node<'_>> {
    let mut child = node;
    while let Some(parent) = child.parent() {
        if parent.kind() == "if_statement"
            && parent
                .child_by_field_name("initializer")
                .is_some_and(|i| within(node, i))
        {
            return Some(parent);
        }
        child = parent;
    }
    None
}

fn within(node: Node<'_>, outer: Node<'_>) -> bool {
    outer.start_byte() <= node.start_byte() && node.end_byte() <= outer.end_byte()
}

/// The first named child that is not an extra (a `comment` can be any child).
fn first_inner(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    let found = node.named_children(&mut cursor).find(|c| !c.is_extra());
    found
}

fn peel_parens(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        match first_inner(node) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

/// The identifier a selector chain is rooted at, through selectors, index expressions,
/// parentheses and the callee of a call (`x.a().b` is rooted at `x`).
fn selector_root(node: Node<'_>) -> Option<Node<'_>> {
    let mut node = node;
    loop {
        node = match node.kind() {
            "identifier" => return Some(node),
            "selector_expression" | "index_expression" => node.child_by_field_name("operand")?,
            "call_expression" => node.child_by_field_name("function")?,
            "parenthesized_expression" => first_inner(node)?,
            _ => return None,
        };
    }
}

/// Names of the methods declared in this file, whatever the receiver type.
fn file_method_names(parsed: &ParsedFile) -> BTreeSet<String> {
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    let names = root
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "method_declaration")
        .filter_map(|n| n.child_by_field_name("name"))
        .map(|n| parsed.node_text(&n).to_owned())
        .collect();
    names
}

fn trace_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("PRISM_GO_HEADER_INIT_TRACE").is_ok_and(|v| v == "1"))
}

#[cfg(test)]
thread_local! {
    /// Test seam: `with_rule_disabled` builds the base producer behaviour in the same process.
    static DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(super) fn with_rule_disabled<T>(f: impl FnOnce() -> T) -> T {
    DISABLED.with(|d| d.set(true));
    let out = f();
    DISABLED.with(|d| d.set(false));
    out
}

#[cfg(test)]
fn enabled_for_test() -> bool {
    !DISABLED.with(|d| d.get())
}

#[cfg(not(test))]
fn enabled_for_test() -> bool {
    true
}
