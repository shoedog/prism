//! Go write-site table (vendored tree-sitter-go 0.25.0 + PR #193; DESIGN 4.4, brief 5.3). The
//! value slots are the generated `slots::go_table`; this file holds the sites, the slots classified
//! by context (an operator, a composite literal's key, a conversion) and the leaf certificate,
//! which answers a type-ambiguous position from the file's declarations (`go_names`).
use super::go_names::{GoNames, Identity, Shape};
use super::invocations::called_with;
use super::slots::go_table::{LEAVES, SLOTS};
use super::walk::named_children;
use super::KindClass::{
    BindingUnmodelled, Deferred, Leaf, Site, Statement, TypeLevel, UnknownValue, Value,
};
use super::{
    FeedRole, FeedVerdict, FileCx, KindClass, LeafClass, LeafVerdict, NotFeedsReason, Pair,
    SiteShape, SlotClass, Table, TargetShape, ValueShape, UNKNOWN_CALL_ARGUMENT,
    UNKNOWN_PROJECTION,
};
use std::ops::Range;
use tree_sitter::Node;

/// Every concrete named kind of the grammar (census Z1). Dispositions DESIGN 4.4 gives in prose:
/// a type-switch alias is a site whose pairs are Unknown until its per-case pairing is specified;
/// variadic and receiver formals are sites with no value; `var_spec_list` and `parameter_list` are
/// containers.
const KINDS: &[(&str, KindClass)] = &[
    ("short_var_declaration", Site),
    ("assignment_statement", Site),
    ("var_spec", Site),
    ("const_spec", Site),
    ("range_clause", Site),
    ("receive_statement", Site),
    ("type_switch_statement", Site),
    ("inc_statement", Site),
    ("dec_statement", Site),
    ("parameter_declaration", Site),
    ("variadic_parameter_declaration", Site),
    ("binary_expression", Value),
    ("unary_expression", Value),
    ("call_expression", Value),
    ("argument_list", Value),
    ("variadic_argument", Value),
    ("selector_expression", Value),
    ("index_expression", Value),
    ("slice_expression", Value),
    ("type_assertion_expression", Value),
    ("type_conversion_expression", Value),
    ("parenthesized_expression", Value),
    ("composite_literal", Value),
    ("literal_value", Value),
    ("keyed_element", Value),
    ("literal_element", Value),
    ("expression_list", Value),
    ("func_literal", Deferred),
    ("type_instantiation_expression", UnknownValue),
    ("import_declaration", BindingUnmodelled),
    ("import_spec", BindingUnmodelled),
    ("import_spec_list", BindingUnmodelled),
    ("package_clause", BindingUnmodelled),
    ("type_declaration", BindingUnmodelled),
    ("type_spec", BindingUnmodelled),
    ("type_alias", BindingUnmodelled),
    ("labeled_statement", BindingUnmodelled),
    ("function_declaration", BindingUnmodelled),
    ("method_declaration", BindingUnmodelled),
    ("field_declaration", BindingUnmodelled),
    ("field_declaration_list", BindingUnmodelled),
    ("method_elem", BindingUnmodelled),
    ("type_parameter_declaration", BindingUnmodelled),
    ("type_parameter_list", BindingUnmodelled),
    ("source_file", Statement),
    ("block", Statement),
    ("statement_list", Statement),
    ("expression_statement", Statement),
    ("if_statement", Statement),
    ("for_statement", Statement),
    ("for_clause", Statement),
    ("expression_switch_statement", Statement),
    ("expression_case", Statement),
    ("type_case", Statement),
    ("default_case", Statement),
    ("select_statement", Statement),
    ("communication_case", Statement),
    ("send_statement", Statement),
    ("return_statement", Statement),
    ("go_statement", Statement),
    ("defer_statement", Statement),
    ("break_statement", Statement),
    ("continue_statement", Statement),
    ("goto_statement", Statement),
    ("fallthrough_statement", Statement),
    ("empty_statement", Statement),
    ("var_declaration", Statement),
    ("var_spec_list", Statement),
    ("const_declaration", Statement),
    ("parameter_list", Statement),
    ("array_type", TypeLevel),
    ("implicit_length_array_type", TypeLevel),
    ("slice_type", TypeLevel),
    ("map_type", TypeLevel),
    ("channel_type", TypeLevel),
    ("pointer_type", TypeLevel),
    ("function_type", TypeLevel),
    ("struct_type", TypeLevel),
    ("interface_type", TypeLevel),
    ("generic_type", TypeLevel),
    ("qualified_type", TypeLevel),
    ("parenthesized_type", TypeLevel),
    ("negated_type", TypeLevel),
    ("type_arguments", TypeLevel),
    ("type_constraint", TypeLevel),
    ("type_elem", TypeLevel),
    ("identifier", Leaf),
    ("blank_identifier", Leaf),
    ("field_identifier", Leaf),
    ("type_identifier", Leaf),
    ("package_identifier", Leaf),
    ("label_name", Leaf),
    ("int_literal", Leaf),
    ("float_literal", Leaf),
    ("imaginary_literal", Leaf),
    ("rune_literal", Leaf),
    ("interpreted_string_literal", Leaf),
    ("interpreted_string_literal_content", Leaf),
    ("raw_string_literal", Leaf),
    ("raw_string_literal_content", Leaf),
    ("escape_sequence", Leaf),
    ("true", Leaf),
    ("false", Leaf),
    ("nil", Leaf),
    ("iota", Leaf),
    ("dot", Leaf),
    ("comment", Leaf),
];

const FIELDS: &[(&str, &[&str])] = &[
    ("short_var_declaration", &["left", "right"]),
    ("assignment_statement", &["left", "operator", "right"]),
    ("var_spec", &["name", "type", "value"]),
    ("const_spec", &["name", "value"]),
    ("range_clause", &["left", "right"]),
    ("receive_statement", &["left", "right"]),
    ("type_switch_statement", &["alias", "value"]),
    ("parameter_declaration", &["name", "type"]),
    ("variadic_parameter_declaration", &["name", "type"]),
    ("function_declaration", &["parameters", "result"]),
    ("method_declaration", &["parameters", "result", "receiver"]),
    ("func_literal", &["parameters", "result", "body"]),
    (
        "call_expression",
        &["function", "arguments", "type_arguments"],
    ),
    ("selector_expression", &["operand", "field"]),
    ("index_expression", &["operand", "index"]),
    ("slice_expression", &["operand"]),
    ("type_assertion_expression", &["operand", "type"]),
    ("type_conversion_expression", &["operand", "type"]),
    ("composite_literal", &["type", "body"]),
    ("keyed_element", &["key", "value"]),
    ("unary_expression", &["operator", "operand"]),
];

static TABLE: Table = Table {
    kinds: KINDS,
    slots: SLOTS,
    leaves: LEAVES,
    non_write_pairs: &["binary_expression"],
    fields: FIELDS,
    // tree-sitter-go parses some calls as conversions (`xs[i](y)`): those may bind a formal too.
    calls: &[
        ("call_expression", "function", "arguments"),
        ("type_conversion_expression", "type", "operand"),
    ],
    literals: &["func_literal"],
    members: &[
        ("selector_expression", "operand"),
        ("qualified_type", "package"),
    ],
    implicit_calls: &[],
    cx: |root, source| Some(GoNames::of(root, source)),
    site,
    rule,
    leaf,
};

pub(super) fn table() -> Option<&'static Table> {
    Some(&TABLE)
}

fn shape<'t>(node: Node<'t>, pairs: Vec<Pair<'t>>) -> Option<SiteShape<'t>> {
    let pairs: Vec<Pair<'t>> = pairs
        .into_iter()
        .filter(|p| !p.targets.is_empty())
        .collect();
    (!pairs.is_empty()).then_some(SiteShape {
        node,
        pairs,
        unknown: None,
        remote: Vec::new(),
        candidates: Vec::new(),
        region: None,
    })
}

fn span(node: Node<'_>) -> Range<usize> {
    node.start_byte()..node.end_byte()
}

/// The array lengths inside a type: a target typed by it takes its length from them.
fn array_lengths<'t>(ty: Option<Node<'t>>, out: &mut Vec<(Node<'t>, &'static str)>) {
    let Some(ty) = ty else { return };
    if ty.kind() == "array_type" {
        if let Some(length) = ty.child_by_field_name("length") {
            out.push((length, "array_length"));
        }
    }
    for child in named_children(ty) {
        array_lengths(Some(child), out);
    }
}

fn peel(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        match named_children(node).as_slice() {
            [inner] => node = *inner,
            _ => break,
        }
    }
    node
}

/// The blank identifier, after peeling parentheses (`(_) = v` writes nothing).
fn is_blank(node: Node<'_>, source: &[u8]) -> bool {
    let node = peel(node);
    node.kind() == "blank_identifier"
        || (node.kind() == "identifier" && node.utf8_text(source).is_ok_and(|t| t == "_"))
}

fn is_deref(node: Node<'_>) -> bool {
    node.kind() == "unary_expression"
        && node
            .child_by_field_name("operator")
            .is_some_and(|o| o.kind() == "*")
}

fn leftmost(mut node: Node<'_>) -> Option<Node<'_>> {
    loop {
        node = match node.kind() {
            "identifier" => return Some(node),
            "selector_expression" | "index_expression" | "unary_expression" => {
                node.child_by_field_name("operand")?
            }
            "call_expression" => node.child_by_field_name("function")?,
            "parenthesized_expression" => *named_children(node).first()?,
            _ => return None,
        }
    }
}

/// One target expression: a name, a selector or index store, or a dereference (pin A9).
fn target(node: Node<'_>, self_read: bool) -> TargetShape<'_> {
    let node = peel(node);
    let operand = node.child_by_field_name("operand");
    let mut t = match node.kind() {
        "identifier" => TargetShape::name(node),
        "selector_expression" => TargetShape {
            base: operand.and_then(leftmost),
            receiver: operand.into_iter().collect(),
            ..TargetShape::name(node)
        },
        "index_expression" => TargetShape {
            base: operand.and_then(leftmost),
            receiver: operand.into_iter().collect(),
            keys: node.child_by_field_name("index").into_iter().collect(),
            ..TargetShape::name(node)
        },
        _ if is_deref(node) => TargetShape {
            base: operand.and_then(leftmost),
            receiver: operand.into_iter().collect(),
            unknown: Some("deref_store"),
            ..TargetShape::name(node)
        },
        _ => TargetShape {
            base: None,
            ..TargetShape::name(node)
        },
    };
    t.self_read = self_read;
    t
}

fn expr(root: Node<'_>, imposed: Option<FeedRole>) -> ValueShape<'_> {
    ValueShape::Expr { root, imposed }
}

/// Children of `left` <- children of `right`: pairwise when the counts are equal, else all <- all.
fn pair_lists<'t>(
    lefts: Vec<Node<'t>>,
    right: Option<Node<'t>>,
    source: &[u8],
    self_read: bool,
    imposed: Option<FeedRole>,
) -> Vec<Pair<'t>> {
    let keep = |n: &Node<'t>| !is_blank(*n, source);
    let Some(right) = right else {
        return Vec::new();
    };
    let rights = if right.kind() == "expression_list" {
        named_children(right)
    } else {
        vec![right]
    };
    if lefts.len() == rights.len() && rights.len() > 1 {
        lefts
            .into_iter()
            .zip(rights)
            .filter(|(l, _)| keep(l))
            .map(|(l, r)| Pair {
                targets: vec![target(l, self_read)],
                value: expr(r, imposed),
            })
            .collect()
    } else {
        vec![Pair {
            targets: lefts
                .into_iter()
                .filter(keep)
                .map(|l| target(l, self_read))
                .collect(),
            value: expr(right, imposed),
        }]
    }
}

fn list_children(node: Option<Node<'_>>) -> Vec<Node<'_>> {
    match node {
        Some(n) if n.kind() == "expression_list" => named_children(n),
        Some(n) => vec![n],
        None => Vec::new(),
    }
}

fn spec<'t>(node: Node<'t>, source: &[u8], is_const: bool) -> Option<SiteShape<'t>> {
    let mut cursor = node.walk();
    let names: Vec<Node<'t>> = node.children_by_field_name("name", &mut cursor).collect();
    let value = node.child_by_field_name("value");
    let pairs = match value {
        Some(_) => pair_lists(names, value, source, false, None),
        None => vec![Pair {
            targets: names
                .into_iter()
                .filter(|n| !is_blank(*n, source))
                .map(TargetShape::name)
                .collect(),
            // A const without a value repeats the previous spec's expression (iota).
            value: if is_const {
                ValueShape::Unknown(UNKNOWN_PROJECTION)
            } else {
                ValueShape::None
            },
        }],
    };
    let mut out = shape(node, pairs)?;
    if value.is_none() {
        array_lengths(node.child_by_field_name("type"), &mut out.remote);
    }
    if is_const && value.is_none() {
        // Go spec: the nearest preceding non-empty expression list of the block is repeated, so
        // its reads may feed these names.
        out.remote = std::iter::successors(node.prev_named_sibling(), |n| n.prev_named_sibling())
            .filter(|n| n.kind() == "const_spec")
            .find_map(|n| n.child_by_field_name("value"))
            .map(|v| (v, UNKNOWN_PROJECTION))
            .into_iter()
            .chain(std::mem::take(&mut out.remote))
            .collect();
    }
    Some(out)
}

/// Positions of a map literal's keyed elements: keys (`key = true`) or values.
fn map_positions(literal: Node<'_>, key: bool) -> Option<Vec<Node<'_>>> {
    let literal = peel(literal);
    if literal.kind() != "composite_literal" {
        return None;
    }
    let ty = literal.child_by_field_name("type")?;
    if ty.kind() != "map_type" {
        return None;
    }
    let body = literal.child_by_field_name("body")?;
    Some(
        named_children(body)
            .into_iter()
            .filter(|e| e.kind() == "keyed_element")
            .filter_map(|e| e.child_by_field_name(if key { "key" } else { "value" }))
            .collect(),
    )
}

/// A literal whose index slot takes positions no token determines: a string, or a slice or array
/// literal without keys whose length (if spelled) is a number.
fn is_indexed_literal(node: Node<'_>) -> bool {
    let node = peel(node);
    match node.kind() {
        "interpreted_string_literal" | "raw_string_literal" => true,
        "composite_literal" => {
            let sized = node
                .child_by_field_name("type")
                .is_some_and(|t| match t.kind() {
                    "slice_type" | "implicit_length_array_type" => true,
                    "array_type" => t
                        .child_by_field_name("length")
                        .is_some_and(|l| l.kind() == "int_literal"),
                    _ => false,
                });
            let keyed = node.child_by_field_name("body").is_some_and(|b| {
                named_children(b)
                    .iter()
                    .any(|e| e.kind() == "keyed_element")
            });
            sized && !keyed
        }
        _ => false,
    }
}

/// `range_clause` by slot (DESIGN 4.4): the second target takes the iterable's elements (a map
/// literal's value positions); the first is the index of a slice, array or string literal
/// (discarded), a map literal's key positions (Key), and Unknown `projection` otherwise.
fn range<'t>(node: Node<'t>, source: &[u8]) -> Option<SiteShape<'t>> {
    let left = list_children(node.child_by_field_name("left"));
    let right = node.child_by_field_name("right")?;
    let mut pairs = Vec::new();
    if let Some(first) = left.first().filter(|n| !is_blank(**n, source)) {
        let value = if let Some(keys) = map_positions(right, true) {
            ValueShape::Parts {
                roots: keys,
                imposed: Some(FeedRole::Key),
            }
        } else if is_indexed_literal(right) {
            ValueShape::Uniform {
                roots: vec![right],
                verdict: FeedVerdict::NotFeeds(NotFeedsReason::DiscardedSlot),
            }
        } else {
            ValueShape::Uniform {
                roots: vec![right],
                verdict: FeedVerdict::Unknown(UNKNOWN_PROJECTION),
            }
        };
        pairs.push(Pair {
            targets: vec![target(*first, false)],
            value,
        });
    }
    if let Some(second) = left.get(1).filter(|n| !is_blank(**n, source)) {
        let value = match map_positions(right, false) {
            Some(values) => ValueShape::Parts {
                roots: values,
                imposed: Some(FeedRole::Element),
            },
            None => expr(right, Some(FeedRole::Element)),
        };
        pairs.push(Pair {
            targets: vec![target(*second, false)],
            value,
        });
    }
    shape(node, pairs)
}

/// Formals of a function, method or function literal (not of a `function_type` or `method_elem`).
/// A parameter or receiver is bound by the calls that may invoke its callable (candidates in its
/// owner; a literal's formals belong to the enclosing function), a receiver also by a method value;
/// a named result's entry value is the zero value. An array length in the type is Unknown.
fn formals<'t>(node: Node<'t>, source: &[u8], cx: &FileCx) -> Option<SiteShape<'t>> {
    let list = node.parent().filter(|p| p.kind() == "parameter_list")?;
    let owner = list.parent()?;
    let fields: &[&str] = match owner.kind() {
        "function_declaration" | "func_literal" => &["parameters", "result"],
        "method_declaration" => &["parameters", "result", "receiver"],
        _ => return None,
    };
    let which = *fields
        .iter()
        .find(|f| owner.child_by_field_name(f).map(|n| n.id()) == Some(list.id()))?;
    let mut cursor = node.walk();
    let targets = node
        .children_by_field_name("name", &mut cursor)
        .filter(|n| !is_blank(*n, source))
        .map(TargetShape::name)
        .collect();
    let mut out = shape(
        node,
        vec![Pair {
            targets,
            value: ValueShape::None,
        }],
    )?;
    array_lengths(node.child_by_field_name("type"), &mut out.remote);
    if which == "result" {
        return Some(out);
    }
    let region = if owner.kind() == "func_literal" {
        std::iter::successors(owner.parent(), |n| n.parent())
            .find(|n| matches!(n.kind(), "function_declaration" | "method_declaration"))
            .or_else(|| std::iter::successors(Some(owner), |n| n.parent()).last())
            .map_or(0..0, span)
    } else {
        span(owner)
    };
    out.candidates = cx
        .invocations
        .candidates(&region, owner.id(), which == "receiver");
    out.region = Some(region);
    if owner.kind() == "func_literal" {
        if let Some(args) = called_with(&TABLE, owner) {
            out.remote.push((args, UNKNOWN_CALL_ARGUMENT));
        }
    }
    Some(out)
}

fn site<'t>(node: Node<'t>, source: &[u8], cx: &FileCx) -> Option<SiteShape<'t>> {
    let field = |name: &str| node.child_by_field_name(name);
    match node.kind() {
        "short_var_declaration" | "assignment_statement" => {
            let compound = field("operator").is_some_and(|o| o.kind() != "=" && o.kind() != ":=");
            let imposed = compound.then_some(FeedRole::Operand);
            let pairs = pair_lists(
                list_children(field("left")),
                field("right"),
                source,
                compound,
                imposed,
            );
            shape(node, pairs)
        }
        "var_spec" => spec(node, source, false),
        "const_spec" => spec(node, source, true),
        "range_clause" => range(node, source),
        "receive_statement" => {
            let left = field("left")?;
            shape(
                node,
                pair_lists(
                    list_children(Some(left)),
                    field("right"),
                    source,
                    false,
                    None,
                ),
            )
        }
        "type_switch_statement" => {
            // The alias takes the asserted value per case; until that pairing is specified
            // every pair is Unknown (design review round 2).
            let targets: Vec<TargetShape<'t>> = list_children(field("alias"))
                .into_iter()
                .filter(|n| !is_blank(*n, source))
                .map(TargetShape::name)
                .collect();
            // The extent ends at the asserted value: the cases are outside it.
            shape(
                node,
                vec![Pair {
                    targets,
                    value: ValueShape::Uniform {
                        roots: vec![field("value")?],
                        verdict: FeedVerdict::Unknown("type_switch_alias"),
                    },
                }],
            )
        }
        "inc_statement" | "dec_statement" => {
            // Pin C3: `i++` reads `i`; the operand feeds itself (role Operand).
            let operand = *named_children(node).first()?;
            shape(
                node,
                vec![Pair {
                    targets: vec![target(operand, true)],
                    value: expr(operand, Some(FeedRole::Operand)),
                }],
            )
        }
        "parameter_declaration" | "variadic_parameter_declaration" => formals(node, source, cx),
        _ => None,
    }
}

/// The field `child` occupies in `parent`.
fn field_of<'t>(parent: Node<'t>, child: Node<'t>) -> Option<&'static str> {
    let mut cursor = parent.walk();
    if cursor.goto_first_child() {
        loop {
            if cursor.node().id() == child.id() {
                return cursor.field_name();
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    None
}

/// `node` through parentheses is the callee of a call.
fn is_callee(node: Node<'_>) -> bool {
    let mut top = node;
    while let Some(p) = top
        .parent()
        .filter(|p| p.kind() == "parenthesized_expression")
    {
        top = p;
    }
    top.parent()
        .is_some_and(|p| p.kind() == "call_expression" && field_of(p, top) == Some("function"))
}

/// `node` through parentheses is a selector's operand (`(*T).M`).
fn is_selector_operand(node: Node<'_>) -> bool {
    let mut top = node;
    while let Some(p) = top
        .parent()
        .filter(|p| p.kind() == "parenthesized_expression")
    {
        top = p;
    }
    top.parent()
        .is_some_and(|p| p.kind() == "selector_expression" && field_of(p, top) == Some("operand"))
}

/// The builtin whose argument list `list` is: `new` takes a type or (Go 1.26) an expression,
/// `make` a type then values. A spelling the file shadows with a value is no builtin: the parser,
/// which prefers a type in these lists, may then have read a value as a type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    New,
    Make,
    Shadowed,
}

fn special_arguments(list: Node<'_>, source: &[u8], cx: &FileCx) -> Option<Special> {
    if list.kind() != "argument_list" {
        return None;
    }
    let callee = list
        .parent()
        .filter(|call| call.kind() == "call_expression")?
        .child_by_field_name("function")
        .map(peel)
        .filter(|f| f.kind() == "identifier")?;
    let name = callee.utf8_text(source).ok()?;
    if !matches!(name, "new" | "make") {
        return None;
    }
    let shadowed = cx
        .go
        .as_ref()
        .is_some_and(|n| n.identity(name, callee.start_byte()) == Identity::Value);
    Some(match (shadowed, name) {
        (true, _) => Special::Shadowed,
        (false, "new") => Special::New,
        _ => Special::Make,
    })
}

/// A position where tree-sitter-go cannot tell a type, a package and a value apart, for an
/// `identifier`: `Some(package_allowed)`, or `None` for a plain value position.
fn ambiguous_value_position(node: Node<'_>, source: &[u8], cx: &FileCx) -> Option<bool> {
    let mut top = node;
    while let Some(p) = top
        .parent()
        .filter(|p| p.kind() == "parenthesized_expression")
    {
        top = p;
    }
    let parent = top.parent()?;
    match (parent.kind(), field_of(parent, top)) {
        ("call_expression", Some("function")) => Some(false),
        ("selector_expression", Some("operand")) => Some(true),
        ("index_expression", Some("index")) => Some(false),
        ("index_expression", Some("operand")) => is_callee(parent).then_some(false),
        ("unary_expression", Some("operand")) => {
            let deref = parent
                .child_by_field_name("operator")
                .is_some_and(|o| o.kind() == "*");
            (deref && (is_callee(parent) || is_selector_operand(parent))).then_some(false)
        }
        ("argument_list", _) if special_arguments(parent, source, cx) == Some(Special::New) => {
            Some(false)
        }
        _ => None,
    }
}

/// A type-kind leaf (`type_identifier`, `package_identifier`) where tree-sitter-go may have parsed
/// a value as a type: the type of a conversion (`xs[i](y)`, `s.f[i](y)`), a call's explicit type
/// arguments, the argument of `new`, or an argument of a shadowed `new` or `make`. Elsewhere
/// (`make`'s type included) it is a type.
fn ambiguous_type_position(node: Node<'_>, source: &[u8], cx: &FileCx) -> bool {
    let mut top = node;
    while let Some(p) = top.parent().filter(|p| {
        matches!(
            p.kind(),
            "generic_type"
                | "type_arguments"
                | "type_elem"
                | "qualified_type"
                | "parenthesized_type"
                | "pointer_type"
        )
    }) {
        top = p;
    }
    let Some(parent) = top.parent() else {
        return false;
    };
    let field = field_of(parent, top);
    (parent.kind() == "type_conversion_expression" && field == Some("type"))
        || (parent.kind() == "call_expression" && field == Some("type_arguments"))
        || matches!(
            special_arguments(parent, source, cx),
            Some(Special::New | Special::Shadowed)
        )
}

fn by_identity(names: Option<&GoNames>, text: &str, at: usize, package_ok: bool) -> LeafVerdict {
    match names.map_or(Identity::Unknown, |n| n.identity(text, at)) {
        Identity::Value => LeafVerdict::Read,
        Identity::Type(_) | Identity::PredeclaredType => LeafVerdict::NotRead,
        Identity::Package if package_ok => LeafVerdict::NotRead,
        Identity::PredeclaredFunc => LeafVerdict::Unknown("predeclared"),
        Identity::Package | Identity::Unknown => LeafVerdict::Unknown("ident"),
    }
}

/// Go names. An `identifier` reads its binding, except where a type or a package may stand in its
/// place: there the file's declarations decide (a value: read; a type, a proved import, a
/// predeclared type: not a read; else Unknown). A type-kind leaf is a type, except where
/// tree-sitter-go parses a value as a type. A field or statement label and the blank identifier
/// are not reads. `true`, `false`, `nil`, `iota` are constants unless the file declares the
/// spelling and the occurrence binds that declaration.
fn leaf(node: Node<'_>, class: LeafClass, source: &[u8], cx: &FileCx) -> LeafVerdict {
    let names = cx.go.as_ref();
    let text = node.utf8_text(source).unwrap_or("");
    let at = node.start_byte();
    match class {
        LeafClass::Read => match ambiguous_value_position(node, source, cx) {
            None => LeafVerdict::Read,
            Some(package_ok) => by_identity(names, text, at, package_ok),
        },
        LeafClass::TypeName | LeafClass::Package => {
            if ambiguous_type_position(node, source, cx) {
                by_identity(names, text, at, class == LeafClass::Package)
            } else {
                LeafVerdict::NotRead
            }
        }
        LeafClass::Label | LeafClass::Blank => LeafVerdict::NotRead,
        LeafClass::Constant => match names {
            Some(n) if n.declares(text) => match n.identity(text, at) {
                Identity::Value => LeafVerdict::Read,
                _ => LeafVerdict::NotRead,
            },
            _ => LeafVerdict::Skip,
        },
    }
}

/// A conversion whose type is surely a type (a type literal, or a name the file proves a type).
fn proven_type(ty: Node<'_>, source: &[u8], cx: &FileCx) -> bool {
    match ty.kind() {
        "array_type"
        | "implicit_length_array_type"
        | "slice_type"
        | "map_type"
        | "channel_type"
        | "function_type"
        | "struct_type"
        | "interface_type"
        | "negated_type" => true,
        "type_identifier" => cx.go.as_ref().is_some_and(|n| {
            matches!(
                n.identity(ty.utf8_text(source).unwrap_or(""), ty.start_byte()),
                Identity::Type(_) | Identity::PredeclaredType
            )
        }),
        "generic_type" => ty
            .child_by_field_name("type")
            .is_some_and(|t| proven_type(t, source, cx)),
        "parenthesized_type" | "pointer_type" => named_children(ty)
            .first()
            .is_some_and(|t| proven_type(*t, source, cx)),
        _ => false,
    }
}

/// The slots the generated table classifies by context.
/// - `unary`: `&x` and `*p` are the value of `x` and `*p` (Same); other operators (`-`, `!`, `^`,
///   `<-`) build a new value (Operand).
/// - `literal_key`: a bare identifier key is a field label under a proven struct type, an
///   expression under a map, array or slice type, and Unknown under a type the file cannot see; a
///   key that is no bare identifier is an expression (a struct key must be a field name).
/// - `conversion_type`: a type literal is a type (Structural); a name or a generic or qualified
///   name may be a callee tree-sitter-go parsed as a type, so it is walked as a callee whose leaves
///   the identity certifies.
/// - `conversion_operand`: a copy under a proven type, else an argument of a possible call.
fn rule(
    name: &'static str,
    parent: Node<'_>,
    child: Node<'_>,
    _index: usize,
    source: &[u8],
    cx: &FileCx,
) -> SlotClass {
    match name {
        "unary" => {
            let address = parent
                .child_by_field_name("operator")
                .is_some_and(|o| matches!(o.kind(), "&" | "*"));
            if address {
                SlotClass::Same
            } else {
                SlotClass::Role(FeedRole::Operand)
            }
        }
        "literal_key" => {
            let bare = match named_children(child).as_slice() {
                [only] => only.kind() == "identifier",
                _ => false,
            };
            if !bare {
                return SlotClass::Same;
            }
            let shape = parent
                .parent()
                .zip(cx.go.as_ref())
                .map_or(Shape::Other, |(lv, n)| n.literal_shape(lv, source));
            match shape {
                Shape::Struct => SlotClass::Label,
                Shape::Map | Shape::Indexed => SlotClass::Same,
                Shape::Other => SlotClass::Undecided("literal_key"),
            }
        }
        "conversion_type" => match child.kind() {
            "type_identifier" | "generic_type" | "qualified_type" | "parenthesized_type"
            | "pointer_type" => SlotClass::Callee,
            _ => SlotClass::Structural,
        },
        "conversion_operand" => {
            let proven = parent
                .child_by_field_name("type")
                .is_some_and(|t| proven_type(t, source, cx));
            if proven {
                SlotClass::Same
            } else {
                SlotClass::Arguments
            }
        }
        _ => SlotClass::Undecided(name),
    }
}
