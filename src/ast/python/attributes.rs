//! Python attribute loads, properties and self-instance methods.

use crate::ast::{ParsedFile, PythonAttributeAccess, PythonAttributeRole, PythonPropertyKind};
use crate::languages::Language;
use std::collections::BTreeSet;
use tree_sitter::Node;

impl ParsedFile {
    /// Python constructor/local-annotation lookup uses enclosing function scopes.
    /// A signature annotation is evaluated outside its own function body.
    pub(crate) fn python_receiver_owner_shadowed(
        &self,
        function: Node<'_>,
        name: &str,
        include_current: bool,
    ) -> bool {
        let mut current = if include_current {
            Some(function)
        } else {
            function.parent()
        };
        while let Some(node) = current {
            if matches!(node.kind(), "function_definition" | "lambda")
                && self
                    .function_local_value_bindings(&node)
                    .is_none_or(|names| names.contains(name))
            {
                return true;
            }
            current = node.parent();
        }
        false
    }

    /// P7 S1: which `@property`-family decorator (if any, exact-match only)
    /// decorates a Python function node from `all_functions()`. Reads
    /// decorator expressions on the raw `decorated_definition` wrapper BEFORE
    /// `unwrap_decorated` strips it (mirrors the existing
    /// `type_providers::python::has_decorator` / flask decorator-reading
    /// convention: iterate `decorated_definition`'s `decorator` children and
    /// read each one's source text directly — no compiled query exists for
    /// `decorator` nodes).
    ///
    /// Exact full-expression match only: `property`, `cached_property`, or
    /// `functools.cached_property`. This is deliberately not a last-segment
    /// match (unlike `has_decorator`'s dataclass check) — `@x.setter` /
    /// `@x.deleter` (whatever `x` is) and any other decorator never match,
    /// so the setter/deleter exclusion falls out of the exact-match rule
    /// itself rather than needing a separate reject list.
    pub(crate) fn python_property_kind(&self, func_node: &Node<'_>) -> Option<PythonPropertyKind> {
        if self.language != Language::Python || func_node.kind() != "decorated_definition" {
            return None;
        }
        let mut cursor = func_node.walk();
        for child in func_node.children(&mut cursor) {
            if child.kind() != "decorator" {
                continue;
            }
            let text = self.node_text(&child).trim();
            let Some(expr) = text.strip_prefix('@') else {
                continue;
            };
            match expr.trim() {
                "property" => return Some(PythonPropertyKind::Property),
                "cached_property" | "functools.cached_property" => {
                    return Some(PythonPropertyKind::CachedProperty)
                }
                _ => {}
            }
        }
        None
    }

    /// Whether `func_node` is a `@classmethod` whose first formal is `cls`.
    pub(crate) fn python_is_class_method(&self, func_node: &Node<'_>) -> bool {
        let mut cursor = func_node.walk();
        let decorated = func_node.children(&mut cursor).any(|child| {
            let text = self.node_text(&child);
            child.kind() == "decorator" && text.trim_start_matches('@').trim() == "classmethod"
        });
        let formals = self.find_parameters_node(func_node);
        let first = formals.and_then(|formals| formals.named_child(0));
        decorated
            && first.is_some_and(|first| self.extract_param_name(&first).as_deref() == Some("cls"))
    }

    /// P7 (F2, codex MAJOR 2; re-fixed per codex re-review): whether
    /// `func_node` (as returned by `all_functions()`) is a genuine Python
    /// instance method whose first POSITIONAL parameter is literally named
    /// `self` — gates tier-1 same-class property narrowing for `self.attr`
    /// in `resolution::python::attribute_access`. (Tier-1 eligibility
    /// ALSO requires `method_owners.contains_key(&caller_id)`, checked there — a `self`
    /// receiver in a non-method has no owner and must route straight to
    /// tier-3, never tier-1-then-drop.)
    ///
    /// `method_owner` (`languages/mod.rs`) marks ANY class-contained
    /// function as owned by its class, including `@staticmethod`/
    /// `@classmethod`-decorated ones — a `@staticmethod def f(self)` has
    /// `self` as an ordinary parameter of unknown type, not a receiver, so
    /// it must not get same-class narrowing. This check is scoped to the P7
    /// property-access path only; it does NOT change `method_owner`'s
    /// semantics or method-CALL resolution's existing behavior.
    ///
    /// The enclosing function MAY legitimately carry other decorators,
    /// including `@property` itself: a getter reading `self.other_prop` is
    /// still a genuine instance method.
    pub(crate) fn python_is_self_instance_method(&self, func_node: &Node<'_>) -> bool {
        if self.language != Language::Python {
            return false;
        }
        if func_node.kind() == "decorated_definition" {
            let mut cursor = func_node.walk();
            for child in func_node.children(&mut cursor) {
                if child.kind() != "decorator" {
                    continue;
                }
                let text = self.node_text(&child).trim();
                let Some(expr) = text.strip_prefix('@') else {
                    continue;
                };
                if matches!(expr.trim(), "staticmethod" | "classmethod") {
                    return false;
                }
            }
        }
        self.python_first_positional_param_is_self(func_node)
    }

    /// P7 (F2 re-fix, codex MAJOR re-review): whether the FIRST POSITIONAL
    /// parameter of a Python function node is literally named `self`.
    ///
    /// Unlike the generic `function_parameter_names` extractor (which
    /// flattens every parameter into a bare name list with no
    /// separator/splat context — the exact gap the re-review flagged),
    /// this walks the `parameters` node's named children directly, in
    /// declaration order:
    /// - A bare `*` (`keyword_separator`), `*args` (`list_splat_pattern`),
    ///   or `**kwargs` (`dictionary_splat_pattern`) encountered before any
    ///   plain parameter FAILS the gate outright — there is no positional
    ///   receiver at all (a keyword-only or splat-only signature).
    /// - A bare `/` (`positional_separator`) is transparent: a `self`
    ///   preceding it is still the first positional parameter
    ///   (`def m(self, /)`).
    /// - The first plain parameter encountered — `identifier`,
    ///   `typed_parameter` (`self: T`), `default_parameter`/
    ///   `typed_default_parameter` (`self=...`) — must be named `self` to
    ///   pass; anything else (including a `tuple_pattern`, which can never
    ///   resolve to a plain name) fails.
    ///
    /// Scoped to the P7 property-access path only via
    /// `python_is_self_instance_method` — never consulted by method-CALL
    /// resolution or `method_owner`.
    fn python_first_positional_param_is_self(&self, func_node: &Node<'_>) -> bool {
        let Some(params) = self.find_parameters_node(func_node) else {
            return false;
        };
        let mut cursor = params.walk();
        for child in params.named_children(&mut cursor) {
            match child.kind() {
                "keyword_separator" | "list_splat_pattern" | "dictionary_splat_pattern" => {
                    return false;
                }
                "positional_separator" => continue,
                _ => {
                    return self.extract_param_name(&child).as_deref() == Some("self");
                }
            }
        }
        false
    }

    /// Every occurrence of an attribute of `attr_names` that the body of `func_node` runs, with
    /// what it does to the attribute. Only the outermost attribute of an assignment target is
    /// written; the ones inside it (`x.attr[k] = v`, `x.attr.y = v`) are read. `x.attr: T`
    /// without a value touches nothing.
    ///
    /// A nested `def` or class body is scanned by its own entry of `all_functions()`. Code that
    /// has no entry of its own (a lambda, a class body, a default value, a decorator) gives its
    /// called attributes only, as the call inventory does; its other reads are a known gap.
    pub(crate) fn python_attribute_accesses<'a>(
        &'a self,
        func_node: &Node<'a>,
        attr_names: &BTreeSet<&str>,
    ) -> Vec<PythonAttributeAccess<'a>> {
        let function = func_node
            .child_by_field_name("definition")
            .unwrap_or(*func_node);
        let mut out = Vec::new();
        if self.language != Language::Python || attr_names.is_empty() {
            return out;
        }
        if let Some(body) = function.child_by_field_name("body") {
            let scan = AttributeScan {
                parsed: self,
                attr_names,
            };
            scan.walk(body, Context::default(), &mut out);
        }
        out
    }
}

#[derive(Clone, Copy, Default)]
struct Context {
    /// The node is an assignment target, with this role for its outermost attribute.
    target: Option<PythonAttributeRole>,
    in_target: bool,
    called_only: bool,
}

struct AttributeScan<'s> {
    parsed: &'s ParsedFile,
    attr_names: &'s BTreeSet<&'s str>,
}

impl AttributeScan<'_> {
    fn walk<'a>(&self, node: Node<'a>, at: Context, out: &mut Vec<PythonAttributeAccess<'a>>) {
        let value = Context { target: None, ..at };
        let target = |role| Context {
            target: Some(role),
            ..at
        };
        let kind = node.kind();
        if kind == "assignment" && node.child_by_field_name("right").is_none() {
            return;
        }
        let left = match kind {
            "assignment" | "for_statement" | "for_in_clause" => Some(PythonAttributeRole::Write),
            "augmented_assignment" => Some(PythonAttributeRole::ReadWrite),
            _ => None,
        };
        let left = left.and_then(|role| Some((node.child_by_field_name("left")?, target(role))));
        let own_scan = node
            .child_by_field_name("body")
            .filter(|_| kind == "function_definition");
        let others = match kind {
            "delete_statement" => target(PythonAttributeRole::Delete),
            "as_pattern_target" => target(PythonAttributeRole::Write),
            "pattern_list"
            | "tuple_pattern"
            | "list_pattern"
            | "list_splat_pattern"
            | "tuple"
            | "list"
            | "list_splat"
            | "expression_list"
            | "parenthesized_expression" => at,
            "attribute" | "subscript" => Context {
                in_target: at.in_target || at.target.is_some(),
                ..value
            },
            "lambda" | "class_definition" | "decorated_definition" | "function_definition" => {
                Context {
                    called_only: true,
                    ..value
                }
            }
            _ => value,
        };
        if kind == "attribute" {
            self.occurrence(node, at, out);
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            match left {
                _ if own_scan == Some(child) => {}
                Some((left, target)) if left == child => self.walk(child, target, out),
                _ => self.walk(child, others, out),
            }
        }
    }

    fn occurrence<'a>(
        &self,
        node: Node<'a>,
        at: Context,
        out: &mut Vec<PythonAttributeAccess<'a>>,
    ) {
        let name = node.child_by_field_name("attribute");
        if !name.is_some_and(|name| self.attr_names.contains(self.parsed.node_text(&name))) {
            return;
        }
        let called = node.parent().is_some_and(|parent| {
            parent.kind() == "call" && parent.child_by_field_name("function") == Some(node)
        });
        let role = match at.target {
            Some(role) => role,
            None if called => PythonAttributeRole::Called,
            None => PythonAttributeRole::Read,
        };
        if at.called_only && role != PythonAttributeRole::Called {
            return;
        }
        out.push(PythonAttributeAccess {
            node,
            role,
            in_target: at.in_target,
        });
    }
}
