//! Python write-site table (tree-sitter-python 0.23.6; DESIGN 4.4, brief 5.2).
use super::walk::named_children;
use super::KindClass::{
    BindingUnmodelled, Deferred, Leaf, Site, Statement, TargetPart, TypeLevel, UnknownValue, Value,
};
use super::{
    children_by, FeedRole, FeedVerdict, KindClass, NotFeedsReason, Pair, SiteShape, Slot, Step,
    Table, TargetShape, ValueShape, UNKNOWN_CALLED_IN_PLACE, UNKNOWN_CROSS_OWNER,
    UNKNOWN_PROJECTION,
};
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
    name_leaves: &["identifier"],
    non_write_pairs: &[
        "binary_operator",
        "boolean_operator",
        "keyword_argument",
        "aliased_import",
        "type_alias_statement",
    ],
    fields: FIELDS,
    site,
    step,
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
    })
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
    let value = match parent.kind() {
        "with_item" => expr(subject, None),
        "except_clause" | "except_group_clause" => ValueShape::None,
        _ if in_match => projection(subject),
        _ => ValueShape::Unknown("as_pattern"),
    };
    let mut out = shape(node, vec![Pair { targets, value }])?;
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

/// The argument list of the call whose callee is `lambda` itself (through parentheses).
fn called_in_place(lambda: Node<'_>) -> Option<Node<'_>> {
    let mut callee = lambda;
    let mut parent = lambda.parent()?;
    while parent.kind() == "parenthesized_expression" {
        callee = parent;
        parent = parent.parent()?;
    }
    (parent.kind() == "call"
        && parent.child_by_field_name("function").map(|f| f.id()) == Some(callee.id()))
    .then(|| parent.child_by_field_name("arguments"))
    .flatten()
}

/// For the formals of a lambda called where it stands: its arguments (they may feed the formals).
fn lambda_arguments(formals: Node<'_>) -> Vec<(Node<'_>, &'static str)> {
    formals
        .parent()
        .filter(|l| l.kind() == "lambda")
        .and_then(called_in_place)
        .map(|args| vec![(args, UNKNOWN_CALLED_IN_PLACE)])
        .unwrap_or_default()
}

fn formals(node: Node<'_>) -> Option<SiteShape<'_>> {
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
    if node.kind() == "lambda_parameters" {
        out.remote = lambda_arguments(node);
    }
    Some(out)
}

fn site<'t>(node: Node<'t>, _source: &[u8]) -> Option<SiteShape<'t>> {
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
            shape(
                node,
                vec![Pair {
                    targets: all_names(alias),
                    value: ValueShape::None,
                }],
            )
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
            shape(
                node,
                vec![Pair {
                    targets,
                    value: ValueShape::None,
                }]
                .into_iter()
                .filter(|p| !p.targets.is_empty())
                .collect(),
            )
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
            if let Some(list) = node.parent().filter(|p| p.kind() == "lambda_parameters") {
                out.remote = lambda_arguments(list);
            }
            Some(out)
        }
        "parameters" | "lambda_parameters" => formals(node),
        _ => None,
    }
}

fn step<'t>(node: Node<'t>, _source: &[u8]) -> Step<'t> {
    use NotFeedsReason::{ControlTest, DiscardedSlot, NotARead, SiteSlot};
    use Slot::{Arguments, Callee, Object, Role, Same, Stop};
    match node.kind() {
        "identifier" => Step::Read,
        "parenthesized_expression"
        | "await"
        | "list_splat"
        | "dictionary_splat"
        | "parenthesized_list_splat"
        | "concatenated_string"
        | "argument_list"
        | "pair"
        | "slice"
        | "format_specifier"
        | "string" => children_by(node, |_, _, _| Same),
        "binary_operator"
        | "boolean_operator"
        | "comparison_operator"
        | "not_operator"
        | "unary_operator"
        | "format_expression" => children_by(node, |_, _, _| Role(FeedRole::Operand)),
        "interpolation" => children_by(node, |f, _, _| match f {
            Some("expression") => Role(FeedRole::Operand),
            _ => Same,
        }),
        "conditional_expression" => children_by(node, |_, _, i| match i {
            1 => Stop(ControlTest),
            _ => Role(FeedRole::Operand),
        }),
        "call" => children_by(node, |f, _, _| match f {
            Some("function") => Callee,
            _ => Arguments,
        }),
        "keyword_argument" => children_by(node, |f, _, _| match f {
            Some("name") => Stop(NotARead),
            _ => Same,
        }),
        "attribute" => children_by(node, |f, _, _| match f {
            Some("object") => Object,
            _ => Stop(NotARead),
        }),
        "subscript" => children_by(node, |f, _, _| match f {
            Some("value") => Object,
            _ => Role(FeedRole::Key),
        }),
        "list" | "tuple" | "set" | "dictionary" | "expression_list" => {
            children_by(node, |_, _, _| Role(FeedRole::Element))
        }
        "list_comprehension"
        | "set_comprehension"
        | "dictionary_comprehension"
        | "generator_expression" => children_by(node, |f, c, _| match (f, c.kind()) {
            (Some("body"), _) => Role(FeedRole::Element),
            (_, "if_clause") => Stop(ControlTest),
            _ => Same,
        }),
        "for_in_clause" => children_by(node, |f, _, _| match f {
            Some("left") => Stop(SiteSlot),
            _ => Role(FeedRole::Element),
        }),
        "named_expression" => children_by(node, |f, _, _| match f {
            Some("name") => Stop(SiteSlot),
            _ => Same,
        }),
        "lambda" => children_by(node, |f, _, _| match f {
            Some("body") => Slot::Deferred,
            _ => Same,
        }),
        "lambda_parameters" => children_by(node, |_, c, _| match c.kind() {
            "default_parameter" | "typed_default_parameter" => Same,
            _ => Slot::Deferred,
        }),
        // Only met inside `lambda_parameters`: the default runs eagerly, the name is the lambda's.
        "default_parameter" | "typed_default_parameter" => children_by(node, |f, _, _| match f {
            Some("value") => Slot::Unknown("lambda_default"),
            Some("type") => Stop(NotARead),
            _ => Slot::Deferred,
        }),
        // DESIGN 4.1: a `yield` operand is a discarded slot (the expression is the sent value).
        "yield" => children_by(node, |_, _, _| Stop(DiscardedSlot)),
        "type" => children_by(node, |_, _, _| Stop(NotARead)),
        "integer"
        | "float"
        | "true"
        | "false"
        | "none"
        | "ellipsis"
        | "string_start"
        | "string_content"
        | "string_end"
        | "escape_sequence"
        | "escape_interpolation"
        | "type_conversion" => Step::Opaque,
        _ => Step::Unknown,
    }
}
