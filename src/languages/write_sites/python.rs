//! Python write-site table (tree-sitter-python 0.23.6; DESIGN 4.4, brief 5.2). The value slots
//! are the generated `slots::python_table`; this file holds the sites, the two slots classified
//! by position (a conditional's test, `yield` against `yield from`) and the leaf certificate.
use super::invocations::called_with;
use super::slots::python_table::{LEAVES, SLOTS};
use super::walk::named_children;
use super::KindClass::{
    BindingUnmodelled, Deferred, Leaf, Site, Statement, TargetPart, TypeLevel, UnknownValue, Value,
};
use super::{
    FeedRole, FeedVerdict, FileCx, KindClass, LeafClass, LeafVerdict, Pair, SiteShape, SlotClass,
    Table, TargetShape, ValueShape, UNKNOWN_CALL_ARGUMENT, UNKNOWN_CROSS_OWNER, UNKNOWN_PROJECTION,
};
use std::ops::Range;
use tree_sitter::Node;

/// Every concrete named kind of the grammar (census Z1). Dispositions DESIGN 4.4 gives in prose:
/// an annotation-only `assignment` (`y: int`) is a site with no value; `future_import_statement`
/// binds no run-time value (not a site); a `match` `as_pattern` is a site whose pairs are Unknown
/// `projection` (its ancestry tells it from a `with` alias, which has a value, and an `except`
/// alias, which has none); `except_clause` and `except_group_clause` carry the `except` alias.
const KINDS: &[(&str, KindClass)] = &[
    ("assignment", Site),
    ("augmented_assignment", Site),
    ("named_expression", Site),
    ("for_statement", Site),
    ("for_in_clause", Site),
    ("as_pattern", Site),
    ("default_parameter", Site),
    ("typed_default_parameter", Site),
    ("parameters", Site),
    ("lambda_parameters", Site),
    ("except_clause", Site),
    ("except_group_clause", Site),
    ("pattern_list", TargetPart),
    ("tuple_pattern", TargetPart),
    ("list_pattern", TargetPart),
    ("list_splat_pattern", TargetPart),
    ("dictionary_splat_pattern", TargetPart),
    ("as_pattern_target", TargetPart),
    ("typed_parameter", TargetPart),
    ("keyword_separator", TargetPart),
    ("positional_separator", TargetPart),
    ("attribute", Value),
    ("await", Value),
    ("binary_operator", Value),
    ("boolean_operator", Value),
    ("call", Value),
    ("argument_list", Value),
    ("keyword_argument", Value),
    ("comparison_operator", Value),
    ("concatenated_string", Value),
    ("conditional_expression", Value),
    ("dictionary", Value),
    ("pair", Value),
    ("dictionary_comprehension", Value),
    ("dictionary_splat", Value),
    ("expression_list", Value),
    ("generator_expression", Value),
    ("if_clause", Value),
    ("interpolation", Value),
    ("format_specifier", Value),
    ("format_expression", Value),
    ("list", Value),
    ("list_comprehension", Value),
    ("list_splat", Value),
    ("parenthesized_list_splat", Value),
    ("not_operator", Value),
    ("parenthesized_expression", Value),
    ("set", Value),
    ("set_comprehension", Value),
    ("slice", Value),
    ("string", Value),
    ("subscript", Value),
    ("tuple", Value),
    ("unary_operator", Value),
    ("lambda", Deferred),
    ("yield", UnknownValue),
    ("import_statement", BindingUnmodelled),
    ("import_from_statement", BindingUnmodelled),
    ("future_import_statement", BindingUnmodelled),
    ("aliased_import", BindingUnmodelled),
    ("wildcard_import", BindingUnmodelled),
    ("dotted_name", BindingUnmodelled),
    ("relative_import", BindingUnmodelled),
    ("import_prefix", BindingUnmodelled),
    ("global_statement", BindingUnmodelled),
    ("nonlocal_statement", BindingUnmodelled),
    ("delete_statement", BindingUnmodelled),
    ("function_definition", BindingUnmodelled),
    ("class_definition", BindingUnmodelled),
    ("decorated_definition", BindingUnmodelled),
    ("decorator", BindingUnmodelled),
    ("type_alias_statement", BindingUnmodelled),
    ("match_statement", BindingUnmodelled),
    ("case_clause", BindingUnmodelled),
    ("case_pattern", BindingUnmodelled),
    ("class_pattern", BindingUnmodelled),
    ("complex_pattern", BindingUnmodelled),
    ("dict_pattern", BindingUnmodelled),
    ("keyword_pattern", BindingUnmodelled),
    ("splat_pattern", BindingUnmodelled),
    ("union_pattern", BindingUnmodelled),
    ("type_parameter", BindingUnmodelled),
    ("module", Statement),
    ("block", Statement),
    ("expression_statement", Statement),
    ("if_statement", Statement),
    ("elif_clause", Statement),
    ("else_clause", Statement),
    ("while_statement", Statement),
    ("try_statement", Statement),
    ("finally_clause", Statement),
    ("with_statement", Statement),
    ("with_clause", Statement),
    ("with_item", Statement),
    ("return_statement", Statement),
    ("raise_statement", Statement),
    ("assert_statement", Statement),
    ("pass_statement", Statement),
    ("break_statement", Statement),
    ("continue_statement", Statement),
    ("print_statement", Statement),
    ("chevron", Statement),
    ("exec_statement", Statement),
    ("type", TypeLevel),
    ("generic_type", TypeLevel),
    ("union_type", TypeLevel),
    ("constrained_type", TypeLevel),
    ("member_type", TypeLevel),
    ("splat_type", TypeLevel),
    ("identifier", Leaf),
    ("integer", Leaf),
    ("float", Leaf),
    ("true", Leaf),
    ("false", Leaf),
    ("none", Leaf),
    ("ellipsis", Leaf),
    ("string_start", Leaf),
    ("string_content", Leaf),
    ("string_end", Leaf),
    ("escape_sequence", Leaf),
    ("escape_interpolation", Leaf),
    ("type_conversion", Leaf),
    ("comment", Leaf),
    ("line_continuation", Leaf),
];

const FIELDS: &[(&str, &[&str])] = &[
    ("assignment", &["left", "right", "type"]),
    ("augmented_assignment", &["left", "right"]),
    ("named_expression", &["name", "value"]),
    ("for_statement", &["left", "right"]),
    ("for_in_clause", &["left", "right"]),
    ("as_pattern", &["alias"]),
    ("default_parameter", &["name", "value"]),
    ("typed_default_parameter", &["name", "type", "value"]),
    ("typed_parameter", &["type"]),
    ("except_clause", &["alias"]),
    ("call", &["function", "arguments"]),
    ("keyword_argument", &["name", "value"]),
    ("attribute", &["object", "attribute"]),
    ("subscript", &["value", "subscript"]),
    ("lambda", &["body", "parameters"]),
    ("match_statement", &["subject"]),
    ("interpolation", &["expression"]),
    ("list_comprehension", &["body"]),
    ("set_comprehension", &["body"]),
    ("dictionary_comprehension", &["body"]),
    ("generator_expression", &["body"]),
];

static TABLE: Table = Table {
    kinds: KINDS,
    slots: SLOTS,
    leaves: LEAVES,
    non_write_pairs: &[
        "binary_operator",
        "boolean_operator",
        "keyword_argument",
        "aliased_import",
        "type_alias_statement",
    ],
    fields: FIELDS,
    calls: &[("call", "function", "arguments")],
    literals: &["lambda"],
    members: &[("attribute", "object")],
    implicit_calls: &["decorator"],
    cx: |_, _| None,
    site,
    rule,
    leaf,
};

pub(super) fn table() -> Option<&'static Table> {
    Some(&TABLE)
}

fn shape<'t>(node: Node<'t>, pairs: Vec<Pair<'t>>) -> Option<SiteShape<'t>> {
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

/// The range of the owner of a node: the innermost enclosing `def` (itself for a `def`), else the
/// module.
fn owner_range(node: Node<'_>) -> Range<usize> {
    std::iter::successors(Some(node), |n| n.parent())
        .find(|n| n.kind() == "function_definition")
        .or_else(|| std::iter::successors(Some(node), |n| n.parent()).last())
        .map_or(0..0, span)
}

/// A formal list's callable: the `def` or `lambda` holding it.
fn callable_of(list: Node<'_>) -> Option<Node<'_>> {
    list.parent()
        .filter(|p| matches!(p.kind(), "function_definition" | "lambda"))
}

/// The formals of `callable` are bound by the calls that may invoke it: candidates in its owner
/// (a `def` is its own owner; a lambda's formals belong to the enclosing one), and the arguments
/// of a call whose callee holds the lambda.
fn bind_formals<'t>(out: &mut SiteShape<'t>, callable: Node<'t>, cx: &FileCx) {
    let region = if callable.kind() == "lambda" {
        callable.parent().map_or(0..0, owner_range)
    } else {
        span(callable)
    };
    let method = callable.kind() == "function_definition"
        && callable
            .parent()
            .map(|p| {
                if p.kind() == "decorated_definition" {
                    p.parent()
                } else {
                    Some(p)
                }
            })
            .flatten()
            .and_then(|block| block.parent())
            .is_some_and(|c| c.kind() == "class_definition");
    out.candidates = cx.invocations.candidates(&region, callable.id(), method);
    out.region = Some(region);
    if callable.kind() == "lambda" {
        if let Some(args) = called_with(&TABLE, callable) {
            out.remote = vec![(args, UNKNOWN_CALL_ARGUMENT)];
        }
    }
}

fn expr(root: Node<'_>, imposed: Option<FeedRole>) -> ValueShape<'_> {
    ValueShape::Expr { root, imposed }
}

/// A slot the syntax cannot pair: every read of the value is Unknown `projection`.
fn projection(root: Node<'_>) -> ValueShape<'_> {
    ValueShape::Uniform {
        roots: vec![root],
        verdict: FeedVerdict::Unknown(UNKNOWN_PROJECTION),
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

/// The name a store target is rooted at (`o` of `o.f[k]`).
fn leftmost(mut node: Node<'_>) -> Option<Node<'_>> {
    loop {
        node = match node.kind() {
            "identifier" => return Some(node),
            "attribute" => node.child_by_field_name("object")?,
            "subscript" => node.child_by_field_name("value")?,
            "call" => node.child_by_field_name("function")?,
            "parenthesized_expression" => *named_children(node).first()?,
            _ => return None,
        }
    }
}

/// One target expression: a name, or a member/subscript store (object to `receiver`, indexes to
/// `keys`, the leftmost name as `base`).
fn target(node: Node<'_>, self_read: bool) -> TargetShape<'_> {
    let node = peel(node);
    let mut t = match node.kind() {
        "attribute" => {
            let object = node.child_by_field_name("object");
            TargetShape {
                node,
                base: object.and_then(leftmost),
                receiver: object.into_iter().collect(),
                keys: Vec::new(),
                self_read,
                unknown: None,
            }
        }
        "subscript" => {
            let value = node.child_by_field_name("value");
            let mut cursor = node.walk();
            TargetShape {
                node,
                base: value.and_then(leftmost),
                receiver: value.into_iter().collect(),
                keys: node
                    .children_by_field_name("subscript", &mut cursor)
                    .collect(),
                self_read,
                unknown: None,
            }
        }
        "identifier" => TargetShape::name(node),
        _ => TargetShape {
            base: None,
            ..TargetShape::name(node)
        },
    };
    t.self_read = self_read;
    t
}

const PATTERNS: &[&str] = &[
    "pattern_list",
    "tuple_pattern",
    "list_pattern",
    "list_splat_pattern",
    "dictionary_splat_pattern",
    "as_pattern_target",
    "tuple",
    "list",
    "expression_list",
    "list_splat",
    "parenthesized_expression",
];

/// Every target of a pattern, all <- all.
fn names<'t>(node: Node<'t>, out: &mut Vec<TargetShape<'t>>) {
    if PATTERNS.contains(&node.kind()) {
        for child in named_children(node) {
            names(child, out);
        }
    } else {
        out.push(target(node, false));
    }
}

fn all_names(node: Node<'_>) -> Vec<TargetShape<'_>> {
    let mut out = Vec::new();
    names(node, &mut out);
    out
}

fn is_sequence_pattern(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "pattern_list" | "tuple_pattern" | "list_pattern"
    )
}

/// Pair a pattern with a value: element-wise against an equal-length literal without a star,
/// all <- all against a single non-literal value, Unknown `projection` otherwise (DESIGN 4.4).
fn pair_pattern<'t>(pattern: Node<'t>, value: Node<'t>, pairs: &mut Vec<Pair<'t>>) {
    if !is_sequence_pattern(pattern) {
        pairs.push(Pair {
            targets: vec![target(pattern, false)],
            value: expr(value, None),
        });
        return;
    }
    let literal = peel(value);
    if !matches!(literal.kind(), "expression_list" | "tuple" | "list") {
        pairs.push(Pair {
            targets: all_names(pattern),
            value: expr(value, None),
        });
        return;
    }
    let left = named_children(pattern);
    let right = named_children(literal);
    let starred = left.iter().any(|n| n.kind() == "list_splat_pattern")
        || right
            .iter()
            .any(|n| matches!(n.kind(), "list_splat" | "parenthesized_list_splat"));
    if left.len() != right.len() || starred {
        pairs.push(Pair {
            targets: all_names(pattern),
            value: projection(value),
        });
        return;
    }
    for (l, r) in left.into_iter().zip(right) {
        pair_pattern(l, r, pairs);
    }
}

fn assignment(node: Node<'_>) -> Option<SiteShape<'_>> {
    if let Some(parent) = node.parent() {
        if parent.kind() == "assignment"
            && parent.child_by_field_name("right").map(|r| r.id()) == Some(node.id())
        {
            return None; // inner link of a chain: the outermost node is the site
        }
    }
    let mut lefts = vec![node.child_by_field_name("left")?];
    let mut innermost = node;
    while let Some(right) = innermost.child_by_field_name("right") {
        if right.kind() != "assignment" {
            break;
        }
        lefts.extend(right.child_by_field_name("left"));
        innermost = right;
    }
    let Some(value) = innermost.child_by_field_name("right") else {
        // `y: int`: an annotation alone binds no value.
        let targets = lefts.into_iter().flat_map(all_names).collect();
        return shape(
            node,
            vec![Pair {
                targets,
                value: ValueShape::None,
            }],
        );
    };
    let mut pairs = Vec::new();
    if lefts.iter().all(|l| !is_sequence_pattern(*l)) {
        let targets = lefts.into_iter().map(|l| target(l, false)).collect();
        pairs.push(Pair {
            targets,
            value: expr(value, None),
        });
    } else {
        for left in lefts {
            pair_pattern(left, value, &mut pairs);
        }
    }
    shape(node, pairs)
}

/// An `except` alias takes the exception its `try` body raises (a `raise`, or any expression or
/// call that fails): the body is a candidate range, and a token of another owner (a callee's
/// `raise`) is Unknown `cross_owner`.
fn raised_into(out: &mut SiteShape<'_>, clause: Node<'_>) {
    if let Some(body) = clause
        .parent()
        .filter(|t| t.kind() == "try_statement")
        .and_then(|t| t.child_by_field_name("body"))
    {
        out.candidates = vec![(span(body), "exception_transfer")];
    }
    out.region = Some(owner_range(clause));
}

/// The alias of an `as_pattern`: its `alias` field, or (in a `match` case) its last child.
fn as_alias(node: Node<'_>) -> Option<Node<'_>> {
    node.child_by_field_name("alias").or_else(|| {
        let children = named_children(node);
        (children.len() >= 2).then(|| children[children.len() - 1])
    })
}

fn as_pattern(node: Node<'_>) -> Option<SiteShape<'_>> {
    let alias = as_alias(node)?;
    let targets = all_names(alias);
    let subject = named_children(node)
        .into_iter()
        .find(|c| c.id() != alias.id())?;
    let parent = node.parent()?;
    let in_match = std::iter::successors(Some(parent), |n| n.parent())
        .take_while(|n| n.kind() != "block" && n.kind() != "module")
        .any(|n| matches!(n.kind(), "case_pattern" | "case_clause"));
    let except = matches!(parent.kind(), "except_clause" | "except_group_clause");
    let value = match parent.kind() {
        "with_item" => expr(subject, None),
        _ if except => ValueShape::None,
        _ if in_match => projection(subject),
        _ => ValueShape::Unknown("as_pattern"),
    };
    let mut out = shape(node, vec![Pair { targets, value }])?;
    if except {
        raised_into(&mut out, parent);
    }
    if in_match {
        // The alias takes the owning `match` statement's subject, or a part of it.
        if let Some(statement) = std::iter::successors(Some(parent), |n| n.parent())
            .find(|n| n.kind() == "match_statement")
        {
            let mut cursor = statement.walk();
            out.remote = statement
                .children_by_field_name("subject", &mut cursor)
                .map(|s| (s, UNKNOWN_PROJECTION))
                .collect();
        }
    }
    Some(out)
}

fn formals<'t>(node: Node<'t>, cx: &FileCx) -> Option<SiteShape<'t>> {
    let mut pairs = Vec::new();
    for child in named_children(node) {
        let targets = match child.kind() {
            "identifier" => vec![TargetShape::name(child)],
            "list_splat_pattern" | "dictionary_splat_pattern" | "tuple_pattern" => all_names(child),
            "typed_parameter" => {
                let ty = child.child_by_field_name("type").map(|t| t.id());
                named_children(child)
                    .into_iter()
                    .filter(|c| Some(c.id()) != ty)
                    .flat_map(all_names)
                    .collect()
            }
            _ => continue, // defaults are their own sites; separators bind nothing
        };
        pairs.push(Pair {
            targets,
            value: ValueShape::None,
        });
    }
    let mut out = shape(node, pairs)?;
    if let Some(callable) = callable_of(node) {
        bind_formals(&mut out, callable, cx);
    }
    Some(out)
}

fn site<'t>(node: Node<'t>, _source: &[u8], cx: &FileCx) -> Option<SiteShape<'t>> {
    let field = |name: &str| node.child_by_field_name(name);
    match node.kind() {
        "assignment" => assignment(node),
        "augmented_assignment" => shape(
            node,
            vec![Pair {
                targets: vec![target(field("left")?, true)],
                value: expr(field("right")?, Some(FeedRole::Operand)),
            }],
        ),
        "named_expression" => shape(
            node,
            vec![Pair {
                targets: vec![target(field("name")?, false)],
                value: expr(field("value")?, None),
            }],
        ),
        "for_statement" | "for_in_clause" => {
            let mut cursor = node.walk();
            let rights: Vec<Node<'t>> = node.children_by_field_name("right", &mut cursor).collect();
            let value = match rights.as_slice() {
                [one] => expr(*one, Some(FeedRole::Element)),
                [] => return None,
                _ => ValueShape::Parts {
                    roots: rights,
                    imposed: Some(FeedRole::Element),
                },
            };
            shape(
                node,
                vec![Pair {
                    targets: all_names(field("left")?),
                    value,
                }],
            )
        }
        "as_pattern" => as_pattern(node),
        "except_clause" => {
            // An alias in the `alias` field itself (an `as_pattern` value is its own site).
            let alias = field("alias")?;
            let mut out = shape(
                node,
                vec![Pair {
                    targets: all_names(alias),
                    value: ValueShape::None,
                }],
            )?;
            raised_into(&mut out, node);
            Some(out)
        }
        "except_group_clause" => {
            // An alias spelled after a bare `as` token, outside an `as_pattern`.
            let mut cursor = node.walk();
            let mut after_as = false;
            let mut targets = Vec::new();
            for child in node.children(&mut cursor) {
                if after_as && child.is_named() {
                    targets.extend(all_names(child));
                }
                after_as = !child.is_named() && child.kind() == "as";
            }
            let mut out = shape(
                node,
                vec![Pair {
                    targets,
                    value: ValueShape::None,
                }]
                .into_iter()
                .filter(|p| !p.targets.is_empty())
                .collect(),
            )?;
            raised_into(&mut out, node);
            Some(out)
        }
        "default_parameter" | "typed_default_parameter" => {
            let mut out = shape(
                node,
                vec![Pair {
                    targets: vec![target(field("name")?, false)],
                    // The default runs in the enclosing scope; the formal belongs to the callable.
                    value: ValueShape::Uniform {
                        roots: vec![field("value")?],
                        verdict: FeedVerdict::Unknown(UNKNOWN_CROSS_OWNER),
                    },
                }],
            )?;
            if let Some(callable) = node.parent().and_then(callable_of) {
                bind_formals(&mut out, callable, cx);
            }
            Some(out)
        }
        "parameters" | "lambda_parameters" => formals(node, cx),
        _ => None,
    }
}

/// The slots the generated table classifies by position: a conditional's test (its second
/// operand), and a `yield` operand (dropped, unless `yield from`, whose value is the
/// subgenerator's return value).
fn rule(
    name: &'static str,
    parent: Node<'_>,
    _child: Node<'_>,
    index: usize,
    _source: &[u8],
    _cx: &FileCx,
) -> SlotClass {
    match name {
        "conditional" if index == 1 => SlotClass::Test,
        "conditional" => SlotClass::Role(FeedRole::Operand),
        "yield" => {
            let mut cursor = parent.walk();
            let from = parent
                .children(&mut cursor)
                .any(|c| !c.is_named() && c.kind() == "from");
            if from {
                SlotClass::Undecided("yield_from")
            } else {
                SlotClass::Discarded
            }
        }
        _ => SlotClass::Undecided(name),
    }
}

/// Python names: an `identifier` reads its binding; `True`, `False` and `None` are keywords
/// (Python 3), never a token.
fn leaf(_node: Node<'_>, class: LeafClass, _source: &[u8], _cx: &FileCx) -> LeafVerdict {
    match class {
        LeafClass::Read => LeafVerdict::Read,
        LeafClass::Constant => LeafVerdict::Skip,
        _ => LeafVerdict::NotRead,
    }
}
