//! React `useState` syntax for `taint-reaches` (#1256): the pairs `[x, setX]`, the setter calls
//! whose argument is a display, the names that stand in that display as a value, and the reads of
//! a state that keep the value of the first render. Which bindings name React comes from the
//! import proof; no spelling such as `React` or `useState` is taken on trust. The walk that uses
//! these facts is in `cpg::react_state`.

use std::collections::{BTreeMap, BTreeSet};

use tree_sitter::Node;

use super::props_keys::{is_transparent_wrapper, strip_transparent_wrappers};
use crate::ast::{is_js_ts_function_like, JsBindingCache, ParsedFile};

/// A `const [x, setX] = useState(..)` of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReactStatePair {
    /// Bytes of the state name in the pattern.
    pub state: (usize, usize),
    pub state_name: String,
    /// The line of the state name.
    pub state_line: usize,
    /// Bytes of the function that owns the pair.
    pub owner: (usize, usize),
}

/// A name that stands as a value in a setter's display: `v`, `e.target.value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SetterName {
    pub bytes: (usize, usize),
    pub line: usize,
    pub base: String,
    pub fields: Vec<String>,
    /// Every occurrence of `base` on `line` reads one binding.
    pub one_binding: bool,
}

/// A call `setX(display)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SetterCall {
    /// Index into [`ReactState::pairs`].
    pub pair: usize,
    pub names: Vec<SetterName>,
}

/// The pairs of a file, in the order of their state names, and the setter calls in byte order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ReactState {
    pub pairs: Vec<ReactStatePair>,
    pub setters: Vec<SetterCall>,
}

/// The React hooks whose callback with a literal `[]` runs, or is made, on the first render only.
const FIRST_RENDER_HOOKS: [&str; 5] = [
    "useEffect",
    "useLayoutEffect",
    "useInsertionEffect",
    "useMemo",
    "useCallback",
];

/// The pair under construction: what a setter call has to resolve to.
struct Declared<'a> {
    declarator: Node<'a>,
    setter_name: String,
    pair: ReactStatePair,
}

impl ParsedFile {
    /// The pairs and setter calls of the file. Empty for another language, and nothing is read
    /// of a file without the text `useState`.
    pub(crate) fn js_ts_react_state(&self) -> ReactState {
        if !self.language.is_js_family() || !self.source.contains("useState") {
            return ReactState::default();
        }
        let mut cache = JsBindingCache::for_arg_follow();
        let (declarators, calls) = self.js_ts_state_syntax();
        let mut declared: Vec<Declared<'_>> = declarators
            .into_iter()
            .filter_map(|declarator| self.js_ts_state_pair(declarator, &mut cache))
            .collect();
        declared.sort_by_key(|pair| pair.pair.state);
        let by_setter: BTreeMap<&str, Vec<usize>> =
            declared
                .iter()
                .enumerate()
                .fold(BTreeMap::new(), |mut map, (index, pair)| {
                    map.entry(pair.setter_name.as_str())
                        .or_default()
                        .push(index);
                    map
                });
        let mut lines = BTreeMap::new();
        let mut setters: Vec<(usize, SetterCall)> = Vec::new();
        for call in calls {
            let Some(callee) = call
                .child_by_field_name("function")
                .filter(|callee| callee.kind() == "identifier")
            else {
                continue;
            };
            let name = self.node_text(&callee);
            let Some(candidates) = by_setter.get(name) else {
                continue;
            };
            let Some((scope, declaration)) = self.js_ts_site_declaration(callee, name, &mut cache)
            else {
                continue;
            };
            let Some(&pair) = candidates
                .iter()
                .find(|&&index| declared[index].declarator.id() == declaration.id())
            else {
                continue;
            };
            if self.js_ts_scoped_written(scope, name, &mut cache) {
                continue;
            }
            let Some(argument) = only_argument(call) else {
                continue;
            };
            let Some(display) = peel(argument)
                .filter(|node| matches!(node.kind(), "object" | "array" | "template_string"))
            else {
                continue;
            };
            let mut values = Vec::new();
            values_of(display, &mut values);
            let names = values
                .into_iter()
                .filter_map(|value| self.js_ts_setter_name(value, &mut lines, &mut cache))
                .collect();
            setters.push((call.start_byte(), SetterCall { pair, names }));
        }
        setters.sort_by_key(|&(at, _)| at);
        ReactState {
            pairs: declared.into_iter().map(|pair| pair.pair).collect(),
            setters: setters.into_iter().map(|(_, call)| call).collect(),
        }
    }

    /// The `const` declarators with an array pattern and a call, and every call, of the file.
    fn js_ts_state_syntax(&self) -> (Vec<Node<'_>>, Vec<Node<'_>>) {
        let (mut declarators, mut calls) = (Vec::new(), Vec::new());
        let mut pending = vec![self.tree.root_node()];
        while let Some(node) = pending.pop() {
            match node.kind() {
                "variable_declarator" => declarators.push(node),
                "call_expression" => calls.push(node),
                _ => {}
            }
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
        }
        declarators.retain(|&declarator| self.js_ts_is_const_declarator(declarator));
        (declarators, calls)
    }

    fn js_ts_is_const_declarator(&self, declarator: Node<'_>) -> bool {
        declarator.parent().is_some_and(|list| {
            list.kind() == "lexical_declaration"
                && list
                    .child_by_field_name("kind")
                    .is_some_and(|kind| self.node_text(&kind) == "const")
        })
    }

    /// Condition 1: two different plain names, no hole, rest or default, and React's `useState`.
    fn js_ts_state_pair<'a>(
        &'a self,
        declarator: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<Declared<'a>> {
        let pattern = declarator
            .child_by_field_name("name")
            .filter(|pattern| pattern.kind() == "array_pattern")?;
        let (state, setter) = two_identifiers(pattern)?;
        let state_name = self.node_text(&state);
        let setter_name = self.node_text(&setter);
        if state_name == setter_name {
            return None;
        }
        let call = declarator
            .child_by_field_name("value")
            .filter(|value| value.kind() == "call_expression")?;
        let callee = call.child_by_field_name("function")?;
        if self.js_ts_react_export(callee, cache).as_deref() != Some("useState") {
            return None;
        }
        let owner = self.js_ts_function_around(&declarator.byte_range())?;
        Some(Declared {
            declarator,
            setter_name: setter_name.to_string(),
            pair: ReactStatePair {
                state: (state.start_byte(), state.end_byte()),
                state_name: state_name.to_string(),
                state_line: state.start_position().row + 1,
                owner: (owner.start_byte(), owner.end_byte()),
            },
        })
    }

    /// The path of a value name, and whether its base is one binding on its line.
    fn js_ts_setter_name<'a>(
        &'a self,
        value: Node<'a>,
        lines: &mut BTreeMap<(String, usize), bool>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<SetterName> {
        let (base, fields) = self.js_ts_member_path(value)?;
        let line = value.start_position().row + 1;
        let one_binding = *lines
            .entry((base.clone(), line))
            .or_insert_with(|| self.js_ts_one_binding_on_line(&base, line, cache));
        Some(SetterName {
            bytes: (value.start_byte(), value.end_byte()),
            line,
            base,
            fields,
            one_binding,
        })
    }

    /// The base and the fields of a name or of a chain of member accesses on a name.
    fn js_ts_member_path(&self, node: Node<'_>) -> Option<(String, Vec<String>)> {
        match node.kind() {
            "identifier" | "shorthand_property_identifier" | "this" => {
                Some((self.node_text(&node).to_string(), Vec::new()))
            }
            "member_expression" => {
                let object = node.child_by_field_name("object").and_then(peel)?;
                let property = node.child_by_field_name("property")?;
                let (base, mut fields) = self.js_ts_member_path(object)?;
                fields.push(self.node_text(&property).to_string());
                Some((base, fields))
            }
            _ => None,
        }
    }

    /// Whether every occurrence of `name` on `line` reads, and reads the same declaration. A
    /// declaration, a write target or a type position is not a read.
    fn js_ts_one_binding_on_line<'a>(
        &'a self,
        name: &str,
        line: usize,
        cache: &mut JsBindingCache<'a>,
    ) -> bool {
        let mut declaration = None;
        for occurrence in self.js_ts_occurrences_on_line(name, line) {
            if !self.js_ts_is_value_read(occurrence) {
                return false;
            }
            let Some((_, found)) = self.js_ts_site_declaration(occurrence, name, cache) else {
                return false;
            };
            if *declaration.get_or_insert(found.id()) != found.id() {
                return false;
            }
        }
        declaration.is_some()
    }

    /// The identifiers spelled `name` on `line`, without the tag names of JSX elements.
    fn js_ts_occurrences_on_line(&self, name: &str, line: usize) -> Vec<Node<'_>> {
        let row = line.saturating_sub(1);
        let (mut found, mut pending) = (Vec::new(), vec![self.tree.root_node()]);
        while let Some(node) = pending.pop() {
            let tag = node.parent().is_some_and(|parent| {
                matches!(
                    parent.kind(),
                    "jsx_opening_element" | "jsx_closing_element" | "jsx_self_closing_element"
                ) && parent.child_by_field_name("name") == Some(node)
            });
            if matches!(
                node.kind(),
                "identifier"
                    | "shorthand_property_identifier"
                    | "shorthand_property_identifier_pattern"
                    | "this"
            ) && node.start_position().row == row
                && self.node_text(&node) == name
                && !tag
            {
                found.push(node);
            }
            let mut cursor = node.walk();
            pending.extend(
                node.named_children(&mut cursor)
                    .take_while(|child| child.start_position().row <= row)
                    .filter(|child| child.end_position().row >= row),
            );
        }
        found
    }

    /// Condition 7: the lines on which every read of the state at `state` (the bytes of its name
    /// in the pattern) lies in a callback that keeps the first render's value: the first argument
    /// of `useEffect`, `useLayoutEffect`, `useInsertionEffect`, `useMemo` or `useCallback` of
    /// React with a literal `[]`, as the outermost function between the component and the read
    /// after skipping locally defined hooks.
    pub(crate) fn js_ts_first_render_lines(&self, state: (usize, usize)) -> BTreeSet<usize> {
        let mut kept = BTreeSet::new();
        let root = self.tree.root_node();
        let Some(binding) = root.descendant_for_byte_range(state.0, state.1) else {
            return kept;
        };
        let name = self.node_text(&binding);
        let Some(component) = self.js_ts_function_around(&(state.0..state.1)) else {
            return kept;
        };
        let mut cache = JsBindingCache::for_arg_follow();
        let Some((_, declarator)) = self.js_ts_site_declaration(binding, name, &mut cache) else {
            return kept;
        };
        let mut reads: BTreeMap<usize, bool> = BTreeMap::new();
        let mut pending = vec![component];
        while let Some(node) = pending.pop() {
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
            if !matches!(node.kind(), "identifier" | "shorthand_property_identifier")
                || self.node_text(&node) != name
                || !self.js_ts_is_value_read(node)
                || self
                    .js_ts_site_declaration(node, name, &mut cache)
                    .is_none_or(|(_, declared)| declared.id() != declarator.id())
            {
                continue;
            }
            let first = self.js_ts_in_first_render(node, component, &mut cache);
            let line = node.start_position().row + 1;
            *reads.entry(line).or_insert(true) &= first;
        }
        kept.extend(
            reads
                .into_iter()
                .filter_map(|(line, first)| first.then_some(line)),
        );
        kept
    }

    fn js_ts_in_first_render<'a>(
        &'a self,
        read: Node<'a>,
        component: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> bool {
        std::iter::successors(Some(read), Node::parent)
            .take_while(|&node| node != component)
            .filter(|&node| {
                is_js_ts_function_like(node.kind()) && !self.js_ts_is_local_hook(node, cache)
            })
            .last()
            .is_some_and(|function| self.js_ts_first_render_callback(function, cache))
    }

    fn js_ts_is_local_hook<'a>(
        &'a self,
        function: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> bool {
        let name = match function.kind() {
            "function_declaration" | "generator_function_declaration" => {
                function.child_by_field_name("name")
            }
            "function_expression" | "arrow_function" | "generator_function" => {
                self.js_ts_local_function_binding(function, cache)
            }
            _ => None,
        };
        name.filter(|name| name.kind() == "identifier")
            .and_then(|name| self.node_text(&name).strip_prefix("use"))
            .and_then(|suffix| suffix.bytes().next())
            .is_some_and(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
    }

    /// The binding that holds the function, possibly through React's `useCallback`.
    fn js_ts_local_function_binding<'a>(
        &'a self,
        function: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<Node<'a>> {
        let mut value = outer_transparent_wrappers(function);
        while let Some((call, _)) = first_argument_call(value) {
            if self.js_ts_react_call_export(call, cache).as_deref() != Some("useCallback") {
                return None;
            }
            value = outer_transparent_wrappers(call);
        }
        let declarator = value.parent()?;
        if declarator.kind() != "variable_declarator"
            || declarator.child_by_field_name("value") != Some(value)
            || !declarator.parent().is_some_and(|list| {
                list.kind() == "lexical_declaration"
                    && list
                        .child_by_field_name("kind")
                        .is_some_and(|kind| matches!(kind.kind(), "const" | "let"))
            })
        {
            return None;
        }
        declarator.child_by_field_name("name")
    }

    fn js_ts_first_render_callback<'a>(
        &'a self,
        function: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> bool {
        let Some((call, arguments)) = first_argument_call(outer_transparent_wrappers(function))
        else {
            return false;
        };
        let Some(dependencies) = arguments
            .get(1)
            .copied()
            .and_then(strip_transparent_wrappers)
        else {
            return false;
        };
        let mut cursor = dependencies.walk();
        if dependencies.kind() != "array"
            || !dependencies
                .children(&mut cursor)
                .filter(|child| !child.is_extra())
                .map(|child| child.kind())
                .eq(["[", "]"])
        {
            return false;
        }
        self.js_ts_react_call_export(call, cache)
            .is_some_and(|hook| FIRST_RENDER_HOOKS.contains(&hook.as_str()))
    }

    fn js_ts_react_call_export<'a>(
        &'a self,
        call: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<String> {
        let mut callee = call.child_by_field_name("function")?;
        while callee.kind() == "parenthesized_expression" {
            callee = *expressions(callee).first()?;
        }
        self.js_ts_react_export(callee, cache)
    }
}

fn outer_transparent_wrappers(operand: Node<'_>) -> Node<'_> {
    let mut outer = operand;
    while let Some(parent) = outer.parent().filter(|&parent| {
        is_transparent_wrapper(parent.kind()) && strip_transparent_wrappers(parent) == Some(operand)
    }) {
        outer = parent;
    }
    outer
}

fn first_argument_call(argument: Node<'_>) -> Option<(Node<'_>, Vec<Node<'_>>)> {
    let list = argument
        .parent()
        .filter(|list| list.kind() == "arguments")?;
    let call = list
        .parent()
        .filter(|call| call.kind() == "call_expression")?;
    let arguments = expressions(list);
    (arguments.first() == Some(&argument)).then_some((call, arguments))
}

/// The named children of `node` that are not comments.
fn expressions(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect()
}

/// The two identifiers of an array pattern that holds nothing else: `[a, b]`.
fn two_identifiers(pattern: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let mut cursor = pattern.walk();
    let parts: Vec<_> = pattern
        .children(&mut cursor)
        .filter(|child| !child.is_extra())
        .map(|child| (child.kind(), child))
        .collect();
    match parts.as_slice() {
        [("[", _), ("identifier", first), (",", _), ("identifier", second), ("]", _)]
        | [("[", _), ("identifier", first), (",", _), ("identifier", second), (",", _), ("]", _)] => {
            Some((*first, *second))
        }
        _ => None,
    }
}

/// The one argument of `call`, when there is exactly one and it is not a spread.
fn only_argument(call: Node<'_>) -> Option<Node<'_>> {
    let list = call
        .child_by_field_name("arguments")
        .filter(|list| list.kind() == "arguments")?;
    match expressions(list).as_slice() {
        [argument] if argument.kind() != "spread_element" => Some(*argument),
        _ => None,
    }
}

/// The expression under `( )`, `as`, `satisfies` and `!`.
fn peel(mut node: Node<'_>) -> Option<Node<'_>> {
    while matches!(
        node.kind(),
        "parenthesized_expression"
            | "as_expression"
            | "satisfies_expression"
            | "non_null_expression"
    ) {
        node = *expressions(node).first()?;
    }
    Some(node)
}

/// Condition 4: the names and member chains that stand in `node` as a value. Conditions,
/// computed keys, calls, `new`, tagged templates, operators, functions and `await` are not
/// followed.
fn values_of<'a>(node: Node<'a>, out: &mut Vec<Node<'a>>) {
    let Some(node) = peel(node) else {
        return;
    };
    let fields = |names: [&str; 2], out: &mut Vec<Node<'a>>| {
        for name in names {
            if let Some(child) = node.child_by_field_name(name) {
                values_of(child, out);
            }
        }
    };
    match node.kind() {
        "identifier" | "shorthand_property_identifier" | "member_expression" => out.push(node),
        "object" | "array" => {
            for child in expressions(node) {
                match child.kind() {
                    "pair" => {
                        if let Some(value) = child.child_by_field_name("value") {
                            values_of(value, out);
                        }
                    }
                    "spread_element" => {
                        if let Some(value) = expressions(child).first() {
                            values_of(*value, out);
                        }
                    }
                    "method_definition" => {}
                    _ => values_of(child, out),
                }
            }
        }
        "template_string" => {
            for substitution in expressions(node)
                .into_iter()
                .filter(|child| child.kind() == "template_substitution")
            {
                if let Some(value) = expressions(substitution).first() {
                    values_of(*value, out);
                }
            }
        }
        "ternary_expression" => fields(["consequence", "alternative"], out),
        "binary_expression" => match node
            .child_by_field_name("operator")
            .map(|operator| operator.kind())
        {
            Some("||" | "??") => fields(["left", "right"], out),
            Some("&&") => {
                if let Some(right) = node.child_by_field_name("right") {
                    values_of(right, out);
                }
            }
            _ => {}
        },
        _ => {}
    }
}

#[cfg(test)]
#[path = "react_state_tests.rs"]
mod tests;
