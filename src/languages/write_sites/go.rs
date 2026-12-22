//! Go write-site table (vendored tree-sitter-go 0.25.0 + PR #193; DESIGN 4.4, brief 5.3).
use super::walk::named_children;
use super::KindClass::{
    BindingUnmodelled, Deferred, Leaf, Site, Statement, TypeLevel, UnknownValue, Value,
};
use super::{
    children_by, FeedRole, FeedVerdict, KindClass, NotFeedsReason, Pair, SiteShape, Slot, Step,
    Table, TargetShape, ValueShape, UNKNOWN_CALLED_IN_PLACE, UNKNOWN_PROJECTION,
};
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

const NAME_LEAVES: &[&str] = &[
    "identifier",
    "field_identifier",
    "type_identifier",
    "package_identifier",
    "label_name",
];

static TABLE: Table = Table {
    kinds: KINDS,
    name_leaves: NAME_LEAVES,
    non_write_pairs: &["binary_expression"],
    fields: FIELDS,
    site,
    step,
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
    })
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

fn is_blank(node: Node<'_>, source: &[u8]) -> bool {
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
    if is_const && value.is_none() {
        // Go spec: the nearest preceding non-empty expression list of the block is repeated, so
        // its reads may feed these names.
        out.remote = std::iter::successors(node.prev_named_sibling(), |n| n.prev_named_sibling())
            .filter(|n| n.kind() == "const_spec")
            .find_map(|n| n.child_by_field_name("value"))
            .map(|v| vec![(v, UNKNOWN_PROJECTION)])
            .unwrap_or_default();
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

fn is_indexed_literal(node: Node<'_>) -> bool {
    let node = peel(node);
    match node.kind() {
        "interpreted_string_literal" | "raw_string_literal" => true,
        "composite_literal" => node.child_by_field_name("type").is_some_and(|t| {
            matches!(
                t.kind(),
                "slice_type" | "array_type" | "implicit_length_array_type"
            )
        }),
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
fn formals<'t>(node: Node<'t>, source: &[u8]) -> Option<SiteShape<'t>> {
    let list = node.parent().filter(|p| p.kind() == "parameter_list")?;
    let owner = list.parent()?;
    let fields: &[&str] = match owner.kind() {
        "function_declaration" | "func_literal" => &["parameters", "result"],
        "method_declaration" => &["parameters", "result", "receiver"],
        _ => return None,
    };
    if !fields
        .iter()
        .any(|f| owner.child_by_field_name(f).map(|n| n.id()) == Some(list.id()))
    {
        return None;
    }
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
    let is_parameters = owner.child_by_field_name("parameters").map(|n| n.id()) == Some(list.id());
    if owner.kind() == "func_literal" && is_parameters {
        // A literal called where it stands: its arguments may feed its formals.
        if let Some(args) = called_in_place(owner) {
            out.remote = vec![(args, UNKNOWN_CALLED_IN_PLACE)];
        }
    }
    Some(out)
}

/// The argument list of the call whose callee is `literal` itself (through parentheses).
fn called_in_place(literal: Node<'_>) -> Option<Node<'_>> {
    let mut callee = literal;
    let mut parent = literal.parent()?;
    while parent.kind() == "parenthesized_expression" {
        callee = parent;
        parent = parent.parent()?;
    }
    (parent.kind() == "call_expression"
        && parent.child_by_field_name("function").map(|f| f.id()) == Some(callee.id()))
    .then(|| parent.child_by_field_name("arguments"))
    .flatten()
}

fn site<'t>(node: Node<'t>, source: &[u8]) -> Option<SiteShape<'t>> {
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
        "parameter_declaration" | "variadic_parameter_declaration" => formals(node, source),
        _ => None,
    }
}

fn step<'t>(node: Node<'t>, _source: &[u8]) -> Step<'t> {
    use NotFeedsReason::NotARead;
    use Slot::{Arguments, Callee, Object, Role, Same, Stop};
    match node.kind() {
        "identifier" => Step::Read,
        "field_identifier" | "type_identifier" | "package_identifier" | "label_name" => {
            Step::Token(NotARead)
        }
        "parenthesized_expression"
        | "argument_list"
        | "variadic_argument"
        | "literal_value"
        | "keyed_element"
        | "literal_element"
        | "expression_list" => children_by(node, |_, _, _| Same),
        "unary_expression" => {
            let address = node
                .child_by_field_name("operator")
                .is_some_and(|o| matches!(o.kind(), "&" | "*"));
            children_by(node, move |_, _, _| {
                if address {
                    Same
                } else {
                    Role(FeedRole::Operand)
                }
            })
        }
        "binary_expression" => children_by(node, |_, _, _| Role(FeedRole::Operand)),
        "call_expression" => children_by(node, |f, _, _| match f {
            Some("function") => Callee,
            Some("type_arguments") => Stop(NotARead),
            _ => Arguments,
        }),
        "selector_expression" => children_by(node, |f, _, _| match f {
            Some("operand") => Object,
            _ => Stop(NotARead),
        }),
        "index_expression" | "slice_expression" => children_by(node, |f, _, _| match f {
            Some("operand") => Object,
            _ => Role(FeedRole::Key),
        }),
        "type_assertion_expression" | "type_conversion_expression" => {
            children_by(node, |f, _, _| match f {
                Some("operand") => Same,
                _ => Stop(NotARead),
            })
        }
        // Pin C2: a key that is an identifier is read (a struct field and a map key look alike).
        "composite_literal" => children_by(node, |f, _, _| match f {
            Some("type") => Stop(NotARead),
            _ => Role(FeedRole::Element),
        }),
        "func_literal" => children_by(node, |_, _, _| Slot::Deferred),
        "array_type"
        | "implicit_length_array_type"
        | "slice_type"
        | "map_type"
        | "channel_type"
        | "pointer_type"
        | "function_type"
        | "struct_type"
        | "interface_type"
        | "generic_type"
        | "qualified_type"
        | "parenthesized_type"
        | "negated_type"
        | "type_arguments"
        | "type_constraint"
        | "type_elem" => children_by(node, |_, _, _| Stop(NotARead)),
        "int_literal"
        | "float_literal"
        | "imaginary_literal"
        | "rune_literal"
        | "interpreted_string_literal"
        | "raw_string_literal"
        | "nil"
        | "true"
        | "false"
        | "iota"
        | "blank_identifier"
        | "dot" => Step::Opaque,
        _ => Step::Unknown,
    }
}
