//! Bounded Go activation summaries. Any unrecognized operation withholds the proof.

use std::collections::BTreeMap;

use tree_sitter::Node;

use crate::ast::go::qualifier_scope::{Descent, GoBindingKind, GoFileBindings};
use crate::ast::ParsedFile;
use crate::call_graph::go::import_index::dir_of;
use crate::call_graph::go::import_sites::GoSiteBinding;
use crate::call_graph::{CallSite, CallSiteOrigin, FunctionId};
use crate::cpg::walk_proofs::syntax::function_at;
use crate::languages::Language;
use crate::resolution::ResolutionConfidence;

use super::{CodePropertyGraph, SameLineOrderView};

#[path = "storage/stdlib.rs"]
mod stdlib;

const MAX_CALL_DEPTH: usize = 4;

#[derive(Clone, Debug, Default)]
struct Effects {
    store: Option<&'static str>,
    reads_storage: bool,
    calls: Vec<FunctionId>,
}

impl Effects {
    fn unknown(reason: &'static str) -> Self {
        Self {
            store: Some(reason),
            reads_storage: true,
            calls: Vec::new(),
        }
    }

    fn include(&mut self, other: Self) {
        self.store = self.store.or(other.store);
        self.reads_storage |= other.reads_storage;
    }
}

/// The parsed body is scanned once per target, across the roots and projections of a walk.
#[derive(Debug, Default)]
pub(in crate::cpg) struct StorageSummaries {
    bodies: BTreeMap<FunctionId, Effects>,
    decisions: BTreeMap<FunctionId, Option<&'static str>>,
}

impl StorageSummaries {
    pub(super) fn refusal(
        &mut self,
        cpg: &CodePropertyGraph,
        view: &dyn SameLineOrderView,
        target: &FunctionId,
    ) -> Option<&'static str> {
        if let Some(&decision) = self.decisions.get(target) {
            return decision;
        }
        let effects = self.summarize(cpg, view, target, &mut Vec::new());
        let decision = if !effects.reads_storage {
            None
        } else {
            effects.store
        };
        self.decisions.insert(target.clone(), decision);
        decision
    }

    fn summarize(
        &mut self,
        cpg: &CodePropertyGraph,
        view: &dyn SameLineOrderView,
        target: &FunctionId,
        active: &mut Vec<FunctionId>,
    ) -> Effects {
        if active.contains(target) {
            return Effects::unknown("recursion");
        }
        if active.len() > MAX_CALL_DEPTH {
            return Effects::unknown("depth");
        }
        let mut effects = self
            .bodies
            .entry(target.clone())
            .or_insert_with(|| body_effects(cpg, view, target))
            .clone();
        let calls = std::mem::take(&mut effects.calls);
        active.push(target.clone());
        for callee in calls {
            effects.include(self.summarize(cpg, view, &callee, active));
        }
        active.pop();
        effects
    }
}

fn body_effects(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    target: &FunctionId,
) -> Effects {
    let Some(file) = view.ledger_file(&target.file) else {
        return Effects::unknown("missing_body");
    };
    if file.language != Language::Go {
        return Effects::unknown("language");
    }
    let Some(function) = function_at(file, target) else {
        return Effects::unknown("missing_body");
    };
    let Some(body) = function.child_by_field_name("body") else {
        return Effects::unknown("missing_body");
    };
    if !file.go_boundary_agreed() || file.tree.root_node().has_error() {
        return Effects::unknown("syntax");
    }
    let mut scan = Scan {
        cpg,
        file,
        target,
        bindings: GoFileBindings::new(file),
        descent: Descent::new(file),
        fresh: BTreeMap::new(),
        effects: Effects::default(),
    };
    scan.collect_initializers(body);
    scan.visit(body);
    // An aggregate or reference result can hand back shared storage for its caller
    // to read. The storage-independent arm certifies only scalar or empty results.
    scan.effects.reads_storage |= function
        .child_by_field_name("result")
        .is_some_and(|result| !scan.scalar_results(result));
    scan.effects
}

struct Scan<'a> {
    cpg: &'a CodePropertyGraph,
    file: &'a ParsedFile,
    target: &'a FunctionId,
    bindings: GoFileBindings<'a>,
    descent: Descent<'a>,
    // Only a single syntactic initialization of the name qualifies. Rebindings, even
    // in sibling scopes, and nontrivial declarations are conservatively refused.
    fresh: BTreeMap<String, Option<(usize, Node<'a>)>>,
    effects: Effects,
}

fn children(node: Node<'_>) -> Vec<Node<'_>> {
    node.named_children(&mut node.walk())
        .filter(|n| !n.is_extra())
        .collect()
}

impl<'a> Scan<'a> {
    fn binding(&mut self, node: Node<'a>) -> crate::ast::go::qualifier_scope::GoBinding {
        let byte = node.start_byte();
        self.bindings
            .binding(self.file.node_text(&node), byte, self.descent.path(byte))
    }

    fn local(&mut self, node: Node<'a>) -> bool {
        matches!(
            self.binding(node).kind,
            GoBindingKind::Parameter
                | GoBindingKind::Receiver
                | GoBindingKind::NamedResult
                | GoBindingKind::ShortVar
                | GoBindingKind::Var
                | GoBindingKind::Const
                | GoBindingKind::InitStatement
                | GoBindingKind::Range
                | GoBindingKind::TypeSwitch
        )
    }

    fn universe(&mut self, name: Node<'a>) -> bool {
        let file = &self.target.file;
        let index = &self.cpg.call_graph.go_import_facts.index;
        matches!(self.binding(name).kind, GoBindingKind::Unresolved)
            && index.directory_is_read(dir_of(file))
            && !index.package_incomplete_for(file)
            && !index
                .package_files(file)
                .any(|p| p.parse_error || p.declares(self.file.node_text(&name)))
            && !self.file.go_has_dot_import()
    }

    fn scalar_results(&mut self, result: Node<'a>) -> bool {
        let scalar = |scan: &mut Self, ty: Node<'a>| {
            matches!(
                scan.file.node_text(&ty),
                "string"
                    | "bool"
                    | "byte"
                    | "rune"
                    | "int"
                    | "int8"
                    | "int16"
                    | "int32"
                    | "int64"
                    | "uint"
                    | "uint8"
                    | "uint16"
                    | "uint32"
                    | "uint64"
                    | "float32"
                    | "float64"
                    | "complex64"
                    | "complex128"
            ) && scan.universe(ty)
        };
        if result.kind() == "parameter_list" {
            children(result).into_iter().all(|param| {
                param
                    .child_by_field_name("type")
                    .is_some_and(|ty| scalar(self, ty))
            })
        } else {
            scalar(self, result)
        }
    }

    fn collect_initializers(&mut self, node: Node<'a>) {
        if matches!(
            node.kind(),
            "short_var_declaration" | "assignment_statement" | "range_clause" | "receive_statement"
        ) {
            if let Some(left) = node.child_by_field_name("left") {
                let init = node
                    .child_by_field_name("right")
                    .map(children)
                    .unwrap_or_default();
                let left = children(left);
                let one_to_one = left.len() == init.len() && node.kind() == "short_var_declaration";
                for (i, name) in left
                    .into_iter()
                    .enumerate()
                    .filter(|(_, n)| n.kind() == "identifier")
                {
                    self.initializer(name, one_to_one.then(|| init[i]));
                }
            }
        }
        if node.kind() == "var_spec" {
            let names: Vec<_> = node
                .children_by_field_name("name", &mut node.walk())
                .collect();
            let values = node
                .child_by_field_name("value")
                .map(children)
                .unwrap_or_default();
            for (i, &name) in names.iter().enumerate() {
                let init = if values.len() == names.len() {
                    values.get(i).copied()
                } else {
                    values
                        .is_empty()
                        .then(|| node.child_by_field_name("type"))
                        .flatten()
                };
                self.initializer(name, init);
            }
        }
        for child in children(node) {
            self.collect_initializers(child);
        }
    }

    fn initializer(&mut self, name: Node<'a>, value: Option<Node<'a>>) {
        self.fresh
            .entry(self.file.node_text(&name).into())
            .and_modify(|old| *old = None)
            .or_insert(value.map(|v| (name.start_byte(), v)));
    }

    fn fresh_shape(&mut self, node: Node<'a>) -> Option<Node<'a>> {
        match node.kind() {
            "identifier" => {
                let (decl, value) = self
                    .fresh
                    .get(self.file.node_text(&node))
                    .copied()
                    .flatten()?;
                (self.binding(node).decl?.start == decl && value.end_byte() <= node.start_byte())
                    .then(|| self.fresh_shape(value))
                    .flatten()
            }
            "composite_literal" => Some(node),
            "slice_expression" => node
                .child_by_field_name("operand")
                .and_then(|base| self.fresh_shape(base))
                .filter(|shape| {
                    shape.child_by_field_name("type").unwrap_or(*shape).kind() == "slice_type"
                }),
            "type_conversion_expression" => {
                let operand = node.child_by_field_name("operand")?;
                (operand.kind() == "nil" && self.universe(operand))
                    .then(|| node.child_by_field_name("type"))
                    .flatten()
                    .filter(|ty| ty.kind() == "slice_type")
            }
            "slice_type" | "array_type" | "map_type" => Some(node),
            "call_expression" => {
                let fun = node.child_by_field_name("function")?;
                (self.file.node_text(&fun) == "make" && self.universe(fun))
                    .then(|| node.child_by_field_name("arguments"))
                    .flatten()
                    .and_then(|args| children(args).first().copied())
                    .filter(|ty| matches!(ty.kind(), "slice_type" | "map_type"))
            }
            "nil" if self.universe(node) => Some(node),
            _ => None,
        }
    }

    fn fresh_slice(&mut self, node: Node<'a>) -> bool {
        self.fresh_shape(node).is_some_and(|shape| {
            let ty = shape.child_by_field_name("type").unwrap_or(shape);
            matches!(ty.kind(), "slice_type" | "nil")
        })
    }

    fn target_write(&mut self, lhs: Node<'a>) {
        if let Some(base) = lhs.child_by_field_name("operand") {
            if base.kind() != "identifier" || !self.local(base) {
                self.visit(base);
            }
        }
        let local = match lhs.kind() {
            "identifier" => self.file.node_text(&lhs) == "_" || self.local(lhs),
            "index_expression" => {
                if let Some(index) = lhs.child_by_field_name("index") {
                    self.visit(index);
                }
                lhs.child_by_field_name("operand")
                    .and_then(|n| self.fresh_shape(n))
                    .is_some_and(|n| {
                        matches!(
                            n.child_by_field_name("type").unwrap_or(n).kind(),
                            "slice_type" | "array_type" | "implicit_length_array_type" | "map_type"
                        )
                    })
            }
            "selector_expression" => {
                // A keyed struct literal names a declared field. An unlisted field could
                // be promoted through a pointer into caller-owned storage.
                lhs.child_by_field_name("operand")
                    .and_then(|n| self.fresh_shape(n))
                    .is_some_and(|n| {
                        let field = lhs
                            .child_by_field_name("field")
                            .map(|f| self.file.node_text(&f));
                        n.child_by_field_name("body").is_some_and(|body| {
                            children(body).iter().any(|key| {
                                key.child_by_field_name("key")
                                    .is_some_and(|k| Some(self.file.node_text(&k)) == field)
                            })
                        })
                    })
            }
            _ => {
                self.visit(lhs);
                false
            }
        };
        if !local {
            self.effects.store.get_or_insert("storage_write");
        }
    }

    fn visit(&mut self, node: Node<'a>) {
        match node.kind() {
            "assignment_statement" | "inc_statement" | "dec_statement" => {
                if let Some(left) = node.child_by_field_name("left") {
                    for lhs in children(left) {
                        self.target_write(lhs);
                    }
                    if node
                        .child_by_field_name("operator")
                        .is_some_and(|op| op.kind() != "=")
                    {
                        self.visit(left);
                    }
                } else {
                    for lhs in children(node) {
                        self.target_write(lhs);
                        self.visit(lhs);
                    }
                }
                if let Some(right) = node.child_by_field_name("right") {
                    self.visit(right);
                }
            }
            "short_var_declaration" => {
                if let Some(right) = node.child_by_field_name("right") {
                    self.visit(right);
                }
            }
            "var_spec" | "const_spec" => {
                if let Some(value) = node.child_by_field_name("value") {
                    self.visit(value);
                }
            }
            "call_expression" => self.call(node),
            "send_statement" => {
                self.effects.store.get_or_insert("channel_send");
                self.effects.reads_storage = true;
            }
            "go_statement" | "defer_statement" | "func_literal" => {
                self.effects
                    .include(Effects::unknown("defer_go_or_closure"));
            }
            "unary_expression" => {
                let operator = node.child_by_field_name("operator").map(|op| op.kind());
                if operator == Some("&") {
                    self.effects.include(Effects::unknown("address"));
                }
                self.effects.reads_storage |= matches!(operator, Some("*" | "<-") | None);
                for child in children(node) {
                    self.visit(child);
                }
            }
            "selector_expression" | "index_expression" | "slice_expression" => {
                self.effects.reads_storage = true;
                for child in children(node) {
                    self.visit(child);
                }
            }
            "identifier" | "true" | "false" | "nil" | "iota" => {
                self.effects.reads_storage |= !self.local(node) && !self.universe(node);
            }
            "range_clause" | "receive_statement" => {
                // Includes assignments to an existing lvalue and receiving through a channel.
                self.effects.include(Effects::unknown("range_or_receive"));
            }
            "composite_literal" => {
                if let Some(body) = node.child_by_field_name("body") {
                    self.visit(body);
                }
            }
            "type_assertion_expression" | "type_conversion_expression" => {
                if let Some(operand) = node.child_by_field_name("operand") {
                    self.visit(operand);
                }
            }
            "keyed_element" => {
                // Keys can be map expressions (a struct field label conservatively counts as a read).
                for child in children(node) {
                    self.visit(child);
                }
            }
            "block"
            | "statement_list"
            | "expression_list"
            | "return_statement"
            | "binary_expression"
            | "parenthesized_expression"
            | "expression_statement"
            | "if_statement"
            | "for_statement"
            | "for_clause"
            | "expression_switch_statement"
            | "expression_case"
            | "default_case"
            | "var_declaration"
            | "const_declaration"
            | "literal_value"
            | "literal_element"
            | "argument_list"
            | "variadic_argument" => {
                for child in children(node) {
                    self.visit(child);
                }
            }
            "blank_identifier"
            | "int_literal"
            | "float_literal"
            | "imaginary_literal"
            | "rune_literal"
            | "interpreted_string_literal"
            | "raw_string_literal"
            | "type_declaration"
            | "break_statement"
            | "continue_statement"
            | "fallthrough_statement"
            | "empty_statement"
            | "field_identifier"
            | "slice_type"
            | "map_type"
            | "array_type"
            | "channel_type"
            | "type_identifier" => {}
            _ => self.effects.include(Effects::unknown("syntax")),
        }
    }

    fn call(&mut self, node: Node<'a>) {
        let (Some(fun), Some(args)) = (
            node.child_by_field_name("function"),
            node.child_by_field_name("arguments"),
        ) else {
            self.effects.include(Effects::unknown("syntax"));
            return;
        };
        let name = self.file.node_text(&fun);
        let sites = self.cpg.call_graph.calls.get(self.target);
        let site = sites.into_iter().flatten().find(|site| {
            site.origin == CallSiteOrigin::Source
                && site.start_byte == node.start_byte()
                && site.end_byte == node.end_byte()
        });
        let args = children(args);
        if fun.kind() == "identifier" && self.universe(fun) {
            match name {
                "append" | "copy" => {
                    if !args.first().is_some_and(|&dest| self.fresh_slice(dest)) {
                        self.effects.store.get_or_insert("append_or_copy");
                    }
                    // Both can read a caller-owned backing array through their operands.
                    self.effects.reads_storage = true;
                }
                "cap" | "len" | "clear" | "delete" | "close" => {
                    if matches!(name, "clear" | "delete" | "close") {
                        self.effects.store.get_or_insert("storage_builtin");
                    }
                    self.effects.reads_storage = true;
                }
                "recover" => self.effects.include(Effects::unknown("recover")),
                "make" | "new" | "complex" | "real" | "imag" | "min" | "max" | "panic"
                | "print" | "println" => {}
                _ => self.repository_call(site, fun),
            }
        } else if site.is_some_and(|site| stdlib::standard_call(self.cpg, site)) {
            self.effects.reads_storage |= site.is_some_and(|site| {
                site.callee_name == "Join"
                    && self
                        .cpg
                        .call_graph
                        .go_import_facts
                        .site_binding(site)
                        .is_some()
            });
        } else {
            self.repository_call(site, fun);
        }
        for arg in args {
            self.visit(arg);
        }
    }

    fn repository_call(&mut self, site: Option<&CallSite>, fun: Node<'a>) {
        let graph = &self.cpg.call_graph;
        let direct = match fun.kind() {
            "identifier" => !self.local(fun),
            "selector_expression" => true,
            _ => false,
        };
        if let Some(site) = site.filter(|_| direct) {
            let resolved = graph.resolve_call_site_binding(site).resolved;
            if !resolved.is_empty()
                && resolved
                    .iter()
                    .all(|entry| entry.confidence == ResolutionConfidence::Exact)
            {
                if fun.kind() == "selector_expression" {
                    if let Some(receiver) = fun.child_by_field_name("operand") {
                        // Package selectors name a function. A receiver expression can read
                        // shared storage or evaluate another call before the method executes.
                        if !matches!(
                            graph.go_import_facts.site_binding(site),
                            Some(GoSiteBinding::Alias(_) | GoSiteBinding::Default(_))
                        ) {
                            self.visit(receiver);
                        }
                    }
                }
                self.effects
                    .calls
                    .extend(resolved.into_iter().map(|entry| entry.target.clone()));
                return;
            }
        }
        self.effects.include(Effects::unknown("uncertain_call"));
    }
}
