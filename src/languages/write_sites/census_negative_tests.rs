//! Negative rows of the census (DESIGN 4.4, Z1 to Z6): each check reports the violation it exists
//! for, on a toy schema or a deliberately broken table, and the relation fixture refuses what it
//! cannot answer.
use super::census::{
    z1_closed, z2_fields, z3_field_pairs, z4_expressions, z5_totality, z6_slots, Fixture, Schema,
};
use super::{
    FileCx, KindClass, LeafClass, LeafVerdict, Pair, SiteShape, SlotClass, Table, TargetShape,
    ValueShape,
};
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

fn no_site<'t>(_: Node<'t>, _: &[u8], _: &FileCx) -> Option<SiteShape<'t>> {
    None
}

fn no_rule(
    name: &'static str,
    _: Node<'_>,
    _: Node<'_>,
    _: usize,
    _: &[u8],
    _: &FileCx,
) -> SlotClass {
    SlotClass::Undecided(name)
}

fn read_leaf(_: Node<'_>, _: LeafClass, _: &[u8], _: &FileCx) -> LeafVerdict {
    LeafVerdict::Read
}

static TOY_TABLE: Table = Table {
    kinds: &[
        ("leaf", KindClass::Leaf),
        ("leaf", KindClass::Leaf),
        ("extra", KindClass::Leaf),
    ],
    slots: &[
        ("pair", "left", "*", SlotClass::Same),
        ("pair", "middle", "*", SlotClass::Same),
    ],
    leaves: &[("leaf", LeafClass::Read)],
    non_write_pairs: &["leaf"],
    fields: &[("pair", &["left", "middle"])],
    calls: &[],
    literals: &[],
    members: &[],
    implicit_calls: &[],
    cx: |_, _| None,
    site: no_site,
    rule: no_rule,
    leaf: read_leaf,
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

#[test]
fn z6_reports_a_missing_row_a_stale_row_and_a_stop_over_a_non_leaf() {
    let errors = z6_slots(&TOY_TABLE, &Schema::from_json(TOY));
    assert!(
        has(&errors, "slot without a row: pair.right -> leaf"),
        "{errors:?}"
    );
    assert!(has(&errors, "stale row: pair.middle -> *"), "{errors:?}");
    const CALLS: &str = r#"[
      {"type": "call", "named": true, "fields": {
        "function": {"types": [{"type": "name", "named": true}]},
        "arguments": {"types": [{"type": "args", "named": true}]}}},
      {"type": "args", "named": true, "children": {"types": [{"type": "name", "named": true}]}},
      {"type": "name", "named": true}
    ]"#;
    static LABELS: Table = Table {
        slots: &[
            ("call", "arguments", "*", SlotClass::Label),
            ("call", "function", "*", SlotClass::Callee),
        ],
        leaves: &[("name", LeafClass::Read)],
        ..TOY_TABLE_PARTS
    };
    let errors = z6_slots(&LABELS, &Schema::from_json(CALLS));
    assert!(
        has(
            &errors,
            "a NOT-A-READ stop over a non-leaf: call.arguments -> args"
        ),
        "{errors:?}"
    );
    assert!(
        has(&errors, "slot without a row: args.* -> name"),
        "{errors:?}"
    );
    assert!(
        z6_slots(&TOY_TABLE, &Schema::from_json(TOY))
            .iter()
            .all(|e| !e.contains("pair.left")),
        "a covered slot reports nothing"
    );
}

/// A Python-shaped site for `t = v` and `d[k] = v`, walked by a leaf rule that loses every name.
fn broken_site<'t>(node: Node<'t>, _: &[u8], _: &FileCx) -> Option<SiteShape<'t>> {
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
        candidates: Vec::new(),
        region: None,
    })
}

fn skip_leaf(_: Node<'_>, _: LeafClass, _: &[u8], _: &FileCx) -> LeafVerdict {
    LeafVerdict::Skip
}

/// Every field a test table shares with the toy one.
const TOY_TABLE_PARTS: Table = Table {
    kinds: &[],
    slots: &[],
    leaves: &[("identifier", LeafClass::Read)],
    non_write_pairs: &[],
    fields: &[],
    calls: &[],
    literals: &[],
    members: &[],
    implicit_calls: &[],
    cx: |_, _| None,
    site: no_site,
    rule: no_rule,
    leaf: read_leaf,
};

static BROKEN: Table = Table {
    site: broken_site,
    leaf: skip_leaf,
    ..TOY_TABLE_PARTS
};

static SITELESS: Table = Table { ..TOY_TABLE_PARTS };

#[test]
fn z5_reports_each_lost_token() {
    let src = "x = a\nd[k] = 1\ny = (b)\n";
    let parsed = ParsedFile::parse("b.py", src, Language::Python).unwrap();
    let errors = z5_totality(&BROKEN, parsed.tree.root_node(), src.as_bytes());
    for needle in [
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
