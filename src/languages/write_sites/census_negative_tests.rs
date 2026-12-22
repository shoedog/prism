//! Negative rows of the census (DESIGN 4.4, Z1 to Z5): each check reports the violation it exists
//! for, on a toy schema or a deliberately broken table, and the relation fixture refuses what it
//! cannot answer.
use super::census::{
    z1_closed, z2_fields, z3_field_pairs, z4_expressions, z5_totality, Fixture, Schema,
};
use super::{KindClass, Pair, SiteShape, Step, Table, TargetShape, ValueShape};
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// `expr` is a supertype over `leaf`, the supertype `inner` (over `leaf` again), an anonymous
/// `+`, an undeclared `ghost` and an entry without a type; `pair` has left and right; one
/// declared entry has no type.
const TOY: &str = r#"[
  {"type": "expr", "named": true, "subtypes": [
    {"type": "leaf", "named": true}, {"type": "inner", "named": true},
    {"type": "+", "named": false}, {"type": "ghost", "named": true}, {"named": true}]},
  {"type": "inner", "named": true, "subtypes": [{"type": "leaf", "named": true}]},
  {"type": "leaf", "named": true},
  {"type": "pair", "named": true, "fields": {
    "left": {"types": [{"type": "leaf", "named": true}]},
    "right": {"types": [{"type": "leaf", "named": true}]}}},
  {"named": true}
]"#;

fn no_site<'t>(_: Node<'t>, _: &[u8]) -> Option<SiteShape<'t>> {
    None
}

fn opaque<'t>(_: Node<'t>, _: &[u8]) -> Step<'t> {
    Step::Opaque
}

static TOY_TABLE: Table = Table {
    kinds: &[
        ("leaf", KindClass::Leaf),
        ("leaf", KindClass::Leaf),
        ("extra", KindClass::Leaf),
    ],
    name_leaves: &["leaf"],
    non_write_pairs: &["leaf"],
    fields: &[("pair", &["left", "middle"])],
    site: no_site,
    step: opaque,
};

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn has(errors: &[String], needle: &str) -> bool {
    errors.iter().any(|e| e.contains(needle))
}

#[test]
fn schema_universe_and_subtypes_skip_supertypes_and_unnamed() {
    let schema = Schema::from_json(TOY);
    assert_eq!(schema.supertypes(), set(&["expr", "inner"]));
    assert_eq!(schema.universe(), set(&["ghost", "leaf", "pair"]));
    assert_eq!(
        schema.subtypes("expr"),
        set(&["ghost", "leaf"]),
        "transitive, each once, without the anonymous `+` or the supertype `inner`"
    );
    assert_eq!(schema.fields_of("pair"), set(&["left", "right"]));
}

#[test]
fn z1_reports_twice_missing_and_foreign_kinds() {
    let errors = z1_closed(&TOY_TABLE, &Schema::from_json(TOY));
    assert!(has(&errors, "kind listed twice: leaf"), "{errors:?}");
    assert!(
        has(&errors, "grammar kind without a class: ghost"),
        "{errors:?}"
    );
    assert!(
        has(&errors, "grammar kind without a class: pair"),
        "{errors:?}"
    );
    assert!(
        has(&errors, "table kind not in the grammar: extra"),
        "{errors:?}"
    );
}

#[test]
fn z2_reports_a_field_the_kind_lacks() {
    let errors = z2_fields(&TOY_TABLE, &Schema::from_json(TOY));
    assert_eq!(errors, vec!["pair has no field middle".to_string()]);
}

#[test]
fn z3_reports_an_undeclared_pair_and_a_stale_declaration() {
    let errors = z3_field_pairs(&TOY_TABLE, &Schema::from_json(TOY));
    assert!(
        has(&errors, "pair: field pair needs exactly one"),
        "{errors:?}"
    );
    assert!(
        has(
            &errors,
            "non_write_pairs holds leaf, which has no field pair"
        ),
        "{errors:?}"
    );
}

#[test]
fn z4_reports_an_expression_kind_without_a_rule() {
    let errors = z4_expressions(&TOY_TABLE, &Schema::from_json(TOY), &["expr"]);
    assert_eq!(
        errors,
        vec!["expression kind ghost has class None".to_string()]
    );
}

/// A Python-shaped site for `t = v` and `d[k] = v`, walked by a step that breaks Z5 three ways.
fn broken_site<'t>(node: Node<'t>, _: &[u8]) -> Option<SiteShape<'t>> {
    if node.kind() != "assignment" {
        return None;
    }
    let left = node.child_by_field_name("left")?;
    let right = node.child_by_field_name("right")?;
    let (receiver, keys) = if left.kind() == "subscript" {
        (
            left.child_by_field_name("value").into_iter().collect(),
            left.child_by_field_name("subscript").into_iter().collect(),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    Some(SiteShape {
        node,
        pairs: vec![Pair {
            targets: vec![TargetShape {
                receiver,
                keys,
                ..TargetShape::name(left)
            }],
            value: ValueShape::Expr {
                root: right,
                imposed: None,
            },
        }],
        unknown: None,
        remote: Vec::new(),
    })
}

fn broken_step<'t>(node: Node<'t>, _: &[u8]) -> Step<'t> {
    match node.kind() {
        "call" => Step::Read,
        "identifier" => Step::Opaque,
        "parenthesized_expression" => Step::Children(Vec::new()),
        _ => Step::Unknown,
    }
}

static BROKEN: Table = Table {
    kinds: &[],
    name_leaves: &["identifier"],
    non_write_pairs: &[],
    fields: &[],
    site: broken_site,
    step: broken_step,
};

static SITELESS: Table = Table {
    kinds: &[],
    name_leaves: &["identifier"],
    non_write_pairs: &[],
    fields: &[],
    site: no_site,
    step: opaque,
};

#[test]
fn z5_reports_each_broken_step_and_lost_token() {
    let src = "x = f(a)\nd[k] = 1\ny = (b)\n";
    let parsed = ParsedFile::parse("b.py", src, Language::Python).unwrap();
    let errors = z5_totality(&BROKEN, parsed.tree.root_node(), src.as_bytes());
    for needle in [
        "call read as a token but is no name leaf",
        "Opaque identifier holds a name leaf",
        "Children of parenthesized_expression omit a child",
        "assignment at 0: group tokens",
        "assignment target 0: own tokens",
    ] {
        assert!(has(&errors, needle), "{needle}: {errors:?}");
    }
    let errors = z5_totality(&SITELESS, parsed.tree.root_node(), src.as_bytes());
    assert_eq!(errors, vec!["no site in the tree".to_string()]);
}

#[test]
#[should_panic(expected = "no FEEDS relation for Rust")]
fn fixture_refuses_a_language_without_a_table() {
    Fixture::new("a.rs", "fn f() {}\n", Language::Rust);
}

#[test]
#[should_panic(expected = "no token `y` #0 on line 1")]
fn fixture_refuses_a_missing_token() {
    Fixture::new("a.py", "t = x\n", Language::Python).token("y", 1, 0);
}

#[test]
#[should_panic(expected = "no site target `x` on line 1")]
fn fixture_refuses_a_missing_target() {
    Fixture::new("a.py", "t = x\n", Language::Python).target("x", 1);
}
