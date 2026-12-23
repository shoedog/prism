use super::capture_regions::{self, JsRegions, Placement, RegionKind};
use super::{census_trace, py_nested_header};
use crate::access_path::AccessPath;
use crate::ast::python::deferred::type_alias_name;
use crate::ast::ParsedFile;
use crate::data_flow::FlowEdge;
use crate::languages::Language;
use std::collections::BTreeSet;
use tree_sitter::Node;

pub(super) struct CaptureFacts<'p> {
    /// Main's rule, every language: bodies of the outermost nested callables.
    ranges: Vec<(usize, usize)>,
    references: BTreeSet<(AccessPath, usize)>,
    /// #660 S1a, JS/TS/TSX owners only: parameter lists, instance field initializers and the
    /// innermost-region belt. Strictly additive to main's rule (`is_capture` ors the two).
    js: Option<JsRegions<'p>>,
    /// `PRISM_RD_CENSUS_TRACE` was on when the facts were built.
    trace: bool,
}

/// Whether `node` is Python's `decorated_definition`: a wrapper that holds a definition, no callable.
fn python_decorated(parsed: &ParsedFile, node: Node<'_>) -> bool {
    parsed.language == Language::Python && node.kind() == "decorated_definition"
}

/// Whether `node` is a Python `type` alias, whose value and bounds are evaluated when they are first
/// read (#1126).
fn python_lazy_alias(parsed: &ParsedFile, node: Node<'_>) -> bool {
    parsed.language == Language::Python
        && node.kind() == "type_alias_statement"
        && type_alias_name(node).is_some()
}

/// The capture facts, with the trace switch injected (tests do not race on the process environment).
pub(super) fn capture_facts_with<'p>(
    parsed: &'p ParsedFile,
    func_node: Node<'_>,
    trace: bool,
) -> CaptureFacts<'p> {
    fn visit(
        parsed: &ParsedFile,
        node: Node<'_>,
        own_callable: usize,
        boundary_kinds: &[&str],
        facts: &mut CaptureFacts,
    ) {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if python_decorated(parsed, child) {
                // Nested, for the walk starts at the owner's own wrapper: a capture as a whole, but
                // for what runs in the owner.
                facts.ranges.push((child.start_byte(), child.end_byte()));
                let eager = py_nested_header::eager_parts(parsed, child);
                collect_unless(parsed, child, &eager, &mut facts.references);
            } else if python_lazy_alias(parsed, child) {
                collect_with_receivers(parsed, child, &mut facts.references);
            } else if child.id() != own_callable
                && is_nested_callable_kind(boundary_kinds, child.kind())
            {
                let body = child.child_by_field_name("body").unwrap_or(child);
                facts.ranges.push((body.start_byte(), body.end_byte()));
                collect_reference_identities(parsed, body, &mut facts.references);
            } else {
                visit(parsed, child, own_callable, boundary_kinds, facts);
            }
        }
    }

    let mut facts = CaptureFacts {
        ranges: Vec::new(),
        references: BTreeSet::new(),
        js: None,
        trace,
    };
    let boundary_kinds = parsed.language.callable_boundary_node_types();
    // A decorated Python owner's `function_definition` is the owner itself, not a nested callable.
    // The walk still starts at the wrapper, so a lambda in a decorator stays a nested body.
    let own_callable = parsed.unwrap_decorated(func_node).id();
    visit(parsed, func_node, own_callable, &boundary_kinds, &mut facts);
    // A region needs a nested callable (main's walk above found none when `ranges` is empty, in any
    // position) or an instance field, and a field needs a class body, hence the `class` keyword.
    if parsed.language.is_js_family()
        && (!facts.ranges.is_empty() || may_hold_class(parsed, func_node))
    {
        facts.js = Some(capture_regions::js_regions(parsed, func_node));
    }
    facts
}

impl<'p> CaptureFacts<'p> {
    /// The JS-family regions (parameter lists, bodies, instance field values), when the owner has any.
    pub(super) fn regions(&self) -> Option<&JsRegions<'p>> {
        self.js.as_ref()
    }
}

/// Whether the owner's source may hold a class body (an over-approximation: any `class` substring).
fn may_hold_class(parsed: &ParsedFile, node: Node<'_>) -> bool {
    parsed.source[node.start_byte()..node.end_byte()].contains("class")
}

/// Main's rule: a use read in a nested body whose def lies in no nested body.
fn main_capture(edge: &FlowEdge, facts: &CaptureFacts) -> bool {
    facts
        .references
        .contains(&(edge.to.path.clone(), edge.to.line))
        && !facts
            .ranges
            .iter()
            .any(|(start, end)| *start <= edge.from.start_byte && edge.from.start_byte < *end)
}

/// The innermost-region belt (JS family): the use lies in a region and the def does not lie in the
/// use's innermost region (directly, or inside a region nested in it). Returns the use's region
/// (`Some(None)`: it cannot be placed, which is a capture). An owner's use endpoint is usually a
/// zero-width line anchor, so the line-keyed reference identity names the region (full path first,
/// base name only when no read on the line spells the full path); a key read both eagerly and in a
/// region, or in different regions, cannot be placed. A use with real bytes is placed by them, and outside every
/// region it is eager and keeps main's rule.
fn region_belt(edge: &FlowEdge, js: &JsRegions<'_>) -> Option<Option<usize>> {
    let use_region = if edge.to.end_byte > edge.to.start_byte {
        // Real bytes place the use before any line lookup; outside every region it is eager.
        Some(js.innermost(edge.to.start_byte)?)
    } else {
        match js.line_region(&edge.to.path, edge.to.line)? {
            Placement::Eager => return None,
            Placement::Ambiguous => None,
            Placement::Region(region) => Some(region),
        }
    };
    match use_region {
        Some(region) if js.within(edge.from.start_byte, region) => None,
        other => Some(other),
    }
}

pub(super) fn is_capture(edge: &FlowEdge, facts: &CaptureFacts) -> bool {
    main_capture(edge, facts)
        || facts
            .js
            .as_ref()
            .is_some_and(|js| region_belt(edge, js).is_some())
}

/// The mechanism of an edge S1a's rules (and not main's) turn into a capture.
pub(super) fn new_mechanism(edge: &FlowEdge, facts: &CaptureFacts) -> Option<&'static str> {
    if main_capture(edge, facts) {
        return None;
    }
    let js = facts.js.as_ref()?;
    let use_region = region_belt(edge, js)?;
    Some(match use_region.map(|region| js.kind(region)) {
        Some(RegionKind::Param) => census_trace::CAPTURE_PARAM,
        Some(RegionKind::Field) => census_trace::CAPTURE_FIELD,
        // A read in a nested body that main's collector did not place at all (a wrapped receiver).
        Some(RegionKind::Body)
            if !facts
                .references
                .contains(&(edge.to.path.clone(), edge.to.line)) =>
        {
            census_trace::CAPTURE_BODY
        }
        Some(RegionKind::Body) | None => census_trace::CAPTURE_REGION,
    })
}

/// `is_capture` for the production classifier: also records the trace line when it is on.
pub(super) fn is_capture_traced(edge: &FlowEdge, facts: &CaptureFacts) -> bool {
    if !facts.trace {
        return is_capture(edge, facts);
    }
    is_capture_to(edge, facts, &mut std::io::stderr().lock())
}

/// `is_capture` that writes the trace line for an edge S1a's rules decide to `out`.
pub(super) fn is_capture_to(
    edge: &FlowEdge,
    facts: &CaptureFacts,
    out: &mut impl std::io::Write,
) -> bool {
    let capture = is_capture(edge, facts);
    if capture && facts.trace {
        if let Some(mechanism) = new_mechanism(edge, facts) {
            census_trace::emit(out, mechanism, edge);
        }
    }
    capture
}

/// The references of a nested decorated Python definition outside the subtrees `eager`: those of a
/// function's body as in every nested callable, those of the rest with what stands in a receiver. The
/// name of a formal is no read, so it does not stand for the read of its default (`def h(v=v)`).
fn collect_unless(
    parsed: &ParsedFile,
    node: Node<'_>,
    eager: &[usize],
    references: &mut BTreeSet<(AccessPath, usize)>,
) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let formal = matches!(node.kind(), "default_parameter" | "typed_default_parameter")
            && node.child_by_field_name("name") == Some(child)
            && !eager.is_empty();
        if formal || eager.contains(&child.id()) {
            continue;
        }
        const PARTS: [&str; 6] = [
            "decorator",
            "function_definition",
            "class_definition",
            "parameters",
            "default_parameter",
            "typed_default_parameter",
        ];
        if PARTS.contains(&child.kind()) {
            collect_unless(parsed, child, eager, references);
        } else if node.kind() == "function_definition"
            && node.child_by_field_name("body") == Some(child)
        {
            collect_reference_identities(parsed, child, references);
        } else {
            collect_with_receivers(parsed, child, references);
        }
    }
}

/// `collect_reference_identities` for a refused part of Python code, together with the reads in the
/// receiver of an attribute (`Box(x).value`, `boxes[x].v`, `(x).v`), which it leaves out (#1126).
fn collect_with_receivers(
    parsed: &ParsedFile,
    node: Node<'_>,
    references: &mut BTreeSet<(AccessPath, usize)>,
) {
    collect_reference_identities(parsed, node, references);
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if node.kind() == "attribute" {
            if let Some(receiver) = node.child_by_field_name("object") {
                collect_reference_identities(parsed, receiver, references);
            }
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
}

fn collect_reference_identities(
    parsed: &ParsedFile,
    node: Node<'_>,
    references: &mut BTreeSet<(AccessPath, usize)>,
) {
    if is_field_access_kind(node.kind()) {
        references.insert((
            AccessPath::from_expr(parsed.node_text(&node)),
            node.start_position().row + 1,
        ));
        if let Some(base) = leftmost_receiver_identifier(parsed, node) {
            references.insert((
                AccessPath::simple(parsed.node_text(&base)),
                base.start_position().row + 1,
            ));
        }
        // Go (A1 #1089 review fold 1): a selector's operand can read other names (`a[x].F`,
        // `g(x).F`, `(a[x]).F`, `l[x:].M()`, `b[x].In.F`); they are reads of the nested body too.
        if parsed.language == Language::Go && go_operands_on() {
            if let Some(operand) = node.child_by_field_name("operand") {
                collect_reference_identities(parsed, operand, references);
            }
        }
        return;
    }

    if parsed.language.is_identifier_node(node.kind()) {
        references.insert((
            AccessPath::simple(parsed.node_text(&node)),
            node.start_position().row + 1,
        ));
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_reference_identities(parsed, child, references);
    }
}

#[cfg(not(test))]
fn go_operands_on() -> bool {
    true
}

#[cfg(test)]
thread_local! {
    static GO_OPERANDS_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn go_operands_on() -> bool {
    !GO_OPERANDS_OFF.with(|off| off.get())
}

/// Run `f` with the Go selector-operand descent switched off on this thread, so a test can show what
/// L2 decides alone. The producer must run on this thread.
#[cfg(test)]
pub(crate) fn without_go_operands<T>(f: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            GO_OPERANDS_OFF.with(|off| off.set(self.0));
        }
    }
    let _reset = Reset(GO_OPERANDS_OFF.with(|off| off.replace(true)));
    f()
}

fn leftmost_receiver_identifier<'a>(parsed: &ParsedFile, mut node: Node<'a>) -> Option<Node<'a>> {
    loop {
        let receiver = node
            .child_by_field_name("argument")
            .or_else(|| node.child_by_field_name("object"))
            .or_else(|| node.child_by_field_name("operand"))
            .or_else(|| node.named_child(0))?;
        if is_field_access_kind(receiver.kind()) {
            node = receiver;
            continue;
        }
        return parsed
            .language
            .is_identifier_node(receiver.kind())
            .then_some(receiver);
    }
}

fn is_field_access_kind(kind: &str) -> bool {
    matches!(
        kind,
        "field_expression"
            | "member_expression"
            | "selector_expression"
            | "attribute"
            | "field_access"
            | "dot_index_expression"
            | "method_index_expression"
    )
}

fn is_nested_callable_kind(boundary_kinds: &[&str], kind: &str) -> bool {
    boundary_kinds.contains(&kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Go read in the operand of a selector inside a nested body is a reference of that body,
    /// whatever the operand's shape (index, call, parentheses, slice, nested selector).
    #[test]
    fn go_selector_operands_are_references_of_the_nested_body() {
        for read in [
            "a[x].F",
            "g(x).F",
            "(a[x]).F",
            "l[x:].M()",
            "b[x].In.F",
            "a[(x)].F",
        ] {
            let source = format!(
                "package pkg\n\nfunc f() int {{\n\tx := 0\n\treturn func() int {{\n\t\treturn {read}\n\t}}()\n}}\n"
            );
            let parsed = ParsedFile::parse("pkg/a.go", &source, Language::Go).unwrap();
            let root = parsed.tree.root_node();
            let mut cursor = root.walk();
            let owner = root
                .children(&mut cursor)
                .find(|n| n.kind() == "function_declaration")
                .unwrap();
            let facts = capture_facts_with(&parsed, owner, false);
            assert!(
                facts.references.contains(&(AccessPath::simple("x"), 6)),
                "{read}: {:?}",
                facts.references
            );
        }
    }

    #[test]
    fn capture_boundaries_match_every_language_callable_boundary() {
        for language in Language::all() {
            let boundary_kinds = language.callable_boundary_node_types();
            for kind in &boundary_kinds {
                assert!(
                    is_nested_callable_kind(&boundary_kinds, kind),
                    "capture classifier drifted from {language:?} boundary {kind}"
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "capture_placement_tests.rs"]
mod placement_tests;
