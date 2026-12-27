//! JS/TS formal parameters: member-only use classification, bare references, rest and arrow formals.

use crate::ast::{ParameterUse, ParsedFile};
use crate::languages::Language;
use std::ops::Range;
use tree_sitter::Node;

#[cfg(test)]
thread_local! {
    static CHAIN_CALL_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The part of a field access before its last field.
fn field_base(access: Node<'_>) -> Option<Node<'_>> {
    ["object", "operand", "argument", "value", "table"]
        .iter()
        .find_map(|field| access.child_by_field_name(field))
}

impl ParsedFile {
    /// PR-C: classify how a formal is used. For Go, `MemberOnly` is what
    /// `go_field_only_reads` admits (#1259). For JS/TS/TSX it is: no bare read (in the body, or in a default of the own
    /// parameter list, #761), at least one `name.<prop>` member
    /// read in the body, callable not parse-recovered, formal not a seam
    /// binding, callable containing no `with` statement and no escaped identifier.
    /// Shared by `data_flow.rs` and `reasoning/seeds.rs` (lockstep).
    pub fn classify_parameter_use(&self, func_node: &Node<'_>, var_name: &str) -> ParameterUse {
        if self.has_bare_references(func_node, var_name)
            || self.js_ts_parameter_list_reads_bare(func_node, var_name)
        {
            return ParameterUse::Bare;
        }
        if !matches!(
            self.language,
            Language::JavaScript | Language::TypeScript | Language::Tsx
        ) {
            return match self.go_field_only_named(*func_node, var_name) {
                Some(_) => ParameterUse::MemberOnly,
                None => ParameterUse::Unused,
            };
        }
        fn recovered(node: Node<'_>) -> bool {
            if node.is_error() || node.is_missing() {
                return true;
            }
            let mut cursor = node.walk();
            let found = node.children(&mut cursor).any(recovered);
            found
        }
        if recovered(*func_node)
            || self.js_ts_seam_binding(func_node, var_name)
            || self.callable_has_escaped_identifier(*func_node)
            || self.callable_has_with_statement(*func_node)
        {
            return ParameterUse::Unused;
        }
        let Some(body) = self.function_body_node(func_node) else {
            return ParameterUse::Unused;
        };
        if self.has_member_read_of(body, var_name) {
            ParameterUse::MemberOnly
        } else {
            ParameterUse::Unused
        }
    }

    /// Whether a Def at this formal's span exists because of the chain-argument rule.
    /// JS/TS already searched member objects for bare reads.
    pub(crate) fn formal_def_requires_chain_arguments(
        &self,
        var_name: &str,
        span: Range<usize>,
    ) -> bool {
        !self.language.is_js_family()
            && self.source.get(span.clone()) == Some(var_name)
            && self.callable_of_formal(span).is_some_and(|function| {
                !self.scan_bare_references(&function, var_name, false)
                    && self.has_bare_references(&function, var_name)
            })
    }

    fn has_member_read_of(&self, node: Node<'_>, var_name: &str) -> bool {
        if node.kind() == "member_expression" {
            if self.language.is_in_erased_type_context(node) {
                // Erased TS positions (`typeof p.x`, interface members) are not reads.
                return false;
            }
            if let Some(object) = node.child_by_field_name("object") {
                if object.kind() == "identifier" && self.node_text(&object) == var_name {
                    return true;
                }
            }
        }
        let mut cursor = node.walk();
        let found = node
            .children(&mut cursor)
            .any(|child| self.has_member_read_of(child, var_name));
        found
    }

    /// Check if a variable has any bare (non-field-access) references in a function
    /// body (excluding the parameter list itself).
    ///
    /// Returns true if the variable is used as a standalone identifier, not just as
    /// the base of a field/member access (e.g., `data` in `use(data)` counts, but
    /// `dev` in `dev.name` does not). Used to decide whether to register a parameter
    /// Def for interprocedural data flow.
    pub fn has_bare_references(&self, func_node: &Node<'_>, var_name: &str) -> bool {
        self.scan_bare_references(func_node, var_name, true)
    }

    fn scan_bare_references(
        &self,
        func_node: &Node<'_>,
        var_name: &str,
        include_chain_arguments: bool,
    ) -> bool {
        if let Some(body) = self.function_body_node(func_node) {
            return self.find_bare_ref(body, var_name, include_chain_arguments);
        }
        self.find_bare_ref_excluding_parameters(
            *func_node,
            func_node,
            var_name,
            include_chain_arguments,
        )
    }

    fn find_bare_ref_excluding_parameters(
        &self,
        node: Node<'_>,
        func_node: &Node<'_>,
        var_name: &str,
        include_chain_arguments: bool,
    ) -> bool {
        if let Some(params) = self.find_parameters_node(func_node) {
            if node.start_byte() >= params.start_byte() && node.end_byte() <= params.end_byte() {
                return false;
            }
        }
        if Self::is_field_access_node(node.kind()) {
            return include_chain_arguments && self.field_base_holds_bare_ref(node, var_name, true);
        }
        if self.language.is_identifier_node(node.kind()) && self.node_text(&node) == var_name {
            if let Some(parent) = node.parent() {
                if Self::is_field_access_node(parent.kind()) {
                    return false;
                }
            }
            return true;
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if self.find_bare_ref_excluding_parameters(
                child,
                func_node,
                var_name,
                include_chain_arguments,
            ) {
                return true;
            }
        }
        false
    }

    /// Whether the bytes are a field access with a call in its base, `wrap(p).x`, `m[wrap(p)].x`:
    /// no access path names it, as `p.x`, `p.a.x`, `a[i].x` or `this.x` are named.
    pub(crate) fn field_access_below_a_call(&self, start: usize, end: usize) -> bool {
        let root = self.tree.root_node();
        root.descendant_for_byte_range(start, end)
            .filter(|node| node.byte_range() == (start..end))
            .and_then(field_base)
            .is_some_and(|base| self.holds_a_call(base))
    }

    fn holds_a_call(&self, node: Node<'_>) -> bool {
        let mut cursor = node.walk();
        let found = self.language.is_call_node(node.kind())
            || node
                .children(&mut cursor)
                .any(|child| self.holds_a_call(child));
        found
    }

    /// `dev` in `dev.name` or `dev->name` is no bare reference, but the base of a field access can
    /// hold one: `db.query(dev).first()`, `wrap(dev).x`. Outside JS/TS only the arguments of a call
    /// in the base count. The chain rule excludes reads such as `m[dev].x` and `f"{dev}".x()`.
    fn field_base_holds_bare_ref(
        &self,
        access: Node<'_>,
        var_name: &str,
        include_chain_arguments: bool,
    ) -> bool {
        field_base(access).is_some_and(|base| {
            if access.kind() == "member_expression" {
                self.find_bare_ref(base, var_name, include_chain_arguments)
            } else {
                include_chain_arguments && self.call_arguments_hold_bare_ref(base, var_name)
            }
        })
    }

    fn call_arguments_hold_bare_ref(&self, node: Node<'_>, var_name: &str) -> bool {
        let is_call = self.language.is_call_node(node.kind());
        #[cfg(test)]
        if is_call {
            CHAIN_CALL_VISITS.with(|visits| visits.set(visits.get() + 1));
        }
        let arguments = is_call
            .then(|| node.child_by_field_name("arguments"))
            .flatten();
        if arguments.is_some_and(|arguments| self.find_bare_ref(arguments, var_name, true)) {
            return true;
        }
        // The argument walk already searched nested calls there. Keep looking in the receiver.
        let mut cursor = node.walk();
        let found = node.children(&mut cursor).any(|child| {
            Some(child) != arguments && self.call_arguments_hold_bare_ref(child, var_name)
        });
        found
    }

    fn find_bare_ref(&self, node: Node<'_>, var_name: &str, include_chain_arguments: bool) -> bool {
        if Self::is_field_access_node(node.kind()) {
            return self.field_base_holds_bare_ref(node, var_name, include_chain_arguments);
        }

        if self.language.is_identifier_node(node.kind()) && self.node_text(&node) == var_name {
            // Check parent: if parent is a field access, this isn't a bare ref.
            if let Some(parent) = node.parent() {
                if Self::is_field_access_node(parent.kind()) {
                    return false;
                }
            }
            return true;
        }

        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if self.find_bare_ref(child, var_name, include_chain_arguments) {
                return true;
            }
        }
        false
    }

    /// js-param-defs PR-A: the single unparenthesised formal of a JS/TS/TSX
    /// `arrow_function` (`x => …`). Tree-sitter stores it in the `parameter`
    /// field, not in a `parameters` list, so `find_parameters_node` is `None`
    /// for this shape. `find_parameters_node` deliberately stays unchanged:
    /// its callers iterate the list's children (an identifier has none) and
    /// several treat `None` as "no list" with their own `parameter` fallback.
    pub(crate) fn js_ts_bare_arrow_parameter<'a>(&self, func_node: &Node<'a>) -> Option<Node<'a>> {
        if !matches!(
            self.language,
            Language::JavaScript | Language::TypeScript | Language::Tsx
        ) || func_node.kind() != "arrow_function"
        {
            return None;
        }
        func_node
            .child_by_field_name("parameter")
            .filter(|param| param.kind() == "identifier" && !param.is_missing())
    }

    /// js-param-defs PR-A: `...name` binds one identifier (the engine-created
    /// array). Destructured rest (`...[a, b]`, `...{a}`) stays refused.
    pub(crate) fn js_ts_rest_identifier<'a>(&self, rest: Node<'a>) -> Option<Node<'a>> {
        if rest.kind() != "rest_pattern" {
            return None;
        }
        let mut cursor = rest.walk();
        let named: Vec<_> = rest
            .named_children(&mut cursor)
            .filter(|child| child.kind() != "comment")
            .collect();
        match named.as_slice() {
            [only] if only.kind() == "identifier" => Some(*only),
            _ => None,
        }
    }

    /// PR-A D11: refuse new shapes if another binding anywhere inside the
    /// owner's body may bind this name. Escaped binding spellings are ambiguous
    /// and fail closed. A nested function declaration's own parameters can
    /// shadow a rest formal when the reference walk uses the byte-based fence.
    pub(crate) fn js_ts_nested_callable_binds_formal(
        &self,
        func_node: &Node<'_>,
        formal: Node<'_>,
    ) -> bool {
        let name = self.node_text(&formal);
        let rest = formal
            .parent()
            .is_some_and(|node| node.kind() == "rest_pattern");
        let boundaries = self.language.callable_boundary_node_types();
        let mut stack: Vec<_> = func_node.child_by_field_name("body").into_iter().collect();
        while let Some(node) = stack.pop() {
            if boundaries.contains(&node.kind())
                && self
                    .find_parameters_node(&node)
                    .or_else(|| node.child_by_field_name("parameter"))
                    .is_some_and(|params| self.js_ts_binding_pattern_may_bind(params, name))
            {
                let declaration = matches!(
                    node.kind(),
                    "function_declaration" | "generator_function_declaration"
                );
                if !rest
                    || !declaration
                    || node.has_error()
                    || self.js_ts_seam_binding(func_node, name)
                {
                    return true;
                }
            }
            let binding = match node.kind() {
                "variable_declarator"
                | "function_expression"
                | "function_declaration"
                | "generator_function"
                | "generator_function_declaration"
                | "class"
                | "class_declaration"
                | "abstract_class_declaration"
                | "enum_declaration"
                | "internal_module"
                | "module" => node.child_by_field_name("name"),
                "catch_clause" => node.child_by_field_name("parameter"),
                "for_in_statement" => node.child_by_field_name("left"),
                _ => None,
            };
            if binding.is_some_and(|binding| self.js_ts_binding_pattern_may_bind(binding, name)) {
                return true;
            }
            let mut cursor = node.walk();
            stack.extend(node.named_children(&mut cursor));
        }
        false
    }

    pub(super) fn js_ts_binding_pattern_may_bind(&self, node: Node<'_>, name: &str) -> bool {
        match node.kind() {
            "identifier" | "type_identifier" | "shorthand_property_identifier_pattern" => {
                let text = self.node_text(&node);
                text == name || text.contains('\\')
            }
            "pair_pattern" => node
                .child_by_field_name("value")
                .is_some_and(|n| self.js_ts_binding_pattern_may_bind(n, name)),
            "assignment_pattern" | "object_assignment_pattern" => node
                .child_by_field_name("left")
                .is_some_and(|n| self.js_ts_binding_pattern_may_bind(n, name)),
            "required_parameter" | "optional_parameter" => node
                .child_by_field_name("pattern")
                .is_some_and(|n| self.js_ts_binding_pattern_may_bind(n, name)),
            "formal_parameters" | "object_pattern" | "array_pattern" | "rest_pattern" => {
                let mut cursor = node.walk();
                let found = node
                    .named_children(&mut cursor)
                    .any(|n| self.js_ts_binding_pattern_may_bind(n, name));
                found
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_without_a_body_reads_no_parameter() {
        let source = "package p\n\nfunc sum(p []byte, q T) (r int)\n";
        let parsed = ParsedFile::parse("sum.go", source, Language::Go).unwrap();
        let function = parsed.all_functions()[0];
        assert!(parsed.function_body_node(&function).is_none());
        for name in ["p", "q"] {
            assert!(!parsed.has_bare_references(&function, name), "{name}");
        }
        assert!(parsed.has_bare_references(&function, "r"));
    }

    #[test]
    fn nested_chain_visits_each_call_once() {
        let expression = (0..23).fold("'x'".to_owned(), |arg, _| format!("wrap({arg}).x"));
        let source = format!("def f(p):\n    return {expression}\n");
        let parsed = ParsedFile::parse("nested.py", &source, Language::Python).unwrap();
        let function = parsed.all_functions()[0];
        CHAIN_CALL_VISITS.with(|visits| visits.set(0));
        assert_eq!(
            parsed.classify_parameter_use(&function, "p"),
            ParameterUse::Unused
        );
        assert_eq!(CHAIN_CALL_VISITS.with(std::cell::Cell::get), 23);
    }
}
