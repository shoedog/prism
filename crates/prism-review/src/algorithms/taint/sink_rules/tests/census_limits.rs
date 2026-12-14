//! Pinned limits of the census (S2-WC): behaviour that is true today, is asserted as it is, and
//! is not a claim that it is right. A change here is a deliberate change of the census.

use super::census_support::*;
use super::*;
use crate::algorithms::taint::sink_rules::census::{join, Admission, Census, Decision, Refusal};
use crate::algorithms::taint::sink_rules::census_pins::{pending_children, READ_KINDS};
use crate::algorithms::taint::sink_rules::old_visits::{Family, Observation, Tag, Visit};
use std::collections::BTreeMap;

const TWO_DEFINITIONS: &str = "function f(x, y, c) {\n  if (c) { x = 1; }\n  audit(y + x);\n}\n";

/// The census of the `audit(y + x)` fixture reached by two definitions of `x` (the formal and
/// the branch write), one pending child keyed by the call argument. The decision of each edge is
/// chosen by the line of its definition (`formal` for line 1, `branch` for line 2); `branch_first`
/// swaps the order in which the two edges are received.
fn two_definitions(branch_first: bool, formal: Decision, branch: Decision) -> Census {
    let config = config("a.js", 1, &["=audit"]);
    let run = observe(
        &[("a.js", TWO_DEFINITIONS, Language::JavaScript)],
        &config,
        |files| {
            let parsed = &files["a.js"];
            let path = |def: &str| {
                let from = loc(
                    parsed,
                    "x",
                    at(parsed, def, "x"),
                    VarAccessKind::Def,
                    1,
                    true,
                );
                let to = loc(
                    parsed,
                    "x",
                    at(parsed, "audit(y + x)", "x"),
                    VarAccessKind::Use,
                    1,
                    true,
                );
                flow(from, to)
            };
            let formal = path("function f(x");
            let branch = path("{ x = 1");
            if branch_first {
                vec![branch, formal]
            } else {
                vec![formal, branch]
            }
        },
    );
    let mut children = pending_children(&run.observation, &run.files);
    for child in &mut children {
        let (round, path, edge) = child.edge.unwrap();
        let from_line = run.observation.rounds[round][path].edges[edge].from.line;
        child.decision = if from_line == 1 {
            formal.clone()
        } else {
            branch.clone()
        };
    }
    census_of(&run, &children)
}

/// The multi-definition cause label of an operand whose edges carry different causes is chosen by
/// a fixed precedence (`CAUSE_PRECEDENCE` in `census.rs`), never by the order the edges arrive in.
/// Children and keys were always order-independent; the `cause` split now is too (S2-JS entry
/// gate, flipped from the S2-WC known-limit row).
#[test]
fn cause_label_is_independent_of_receipt_order_for_two_definitions() {
    let pending = Decision::Pending;
    let unresolved = Decision::Refused(Refusal::UnresolvedBinding);
    let causes = |c: &Census| {
        (
            c.count("multi_rd.cause.pending"),
            c.count("multi_rd.cause.unresolved_binding"),
        )
    };

    // Different decisions: both orders name the same cause, the higher-precedence one.
    let formal_first = two_definitions(false, pending.clone(), unresolved.clone());
    let branch_first = two_definitions(true, pending.clone(), unresolved.clone());
    for census in [&formal_first, &branch_first] {
        assert_eq!(census.count("children.total"), 1);
        assert_eq!(census.count("multi_rd.children"), 1);
        assert_eq!(census.count("multi_rd.keys"), 1);
    }
    assert_eq!(causes(&formal_first), causes(&branch_first));
    assert_eq!(
        causes(&formal_first),
        (0, 1),
        "unresolved_binding outranks pending"
    );
    // The same holds with the decisions swapped between the definitions.
    let swapped_a = two_definitions(false, unresolved.clone(), pending.clone());
    let swapped_b = two_definitions(true, unresolved.clone(), pending.clone());
    assert_eq!(causes(&swapped_a), (0, 1));
    assert_eq!(causes(&swapped_b), (0, 1));

    // Control: the same decision on both edges gives that decision's cause in both orders.
    for (same, expected) in [(pending, (1, 0)), (unresolved, (0, 1))] {
        let a = two_definitions(false, same.clone(), same.clone());
        let b = two_definitions(true, same.clone(), same.clone());
        assert_eq!(a.count("multi_rd.children"), 1);
        assert_eq!(b.count("multi_rd.children"), 1);
        assert_eq!(causes(&a), expected, "{same:?}");
        assert_eq!(causes(&b), expected, "{same:?}");
    }

    // Counts of children and keys do not change with the cause.
    assert_eq!(
        formal_first.count("multi_rd.children") + formal_first.count("multi_rd.unknown"),
        1
    );
}

/// A fixture whose assignment value is `rhs`, an edge-driven visit of the configured name on the
/// assignment target, and an edge destination exactly on `rhs`. Returns the node kind found at
/// the destination, the number of pending children, and the number of unreached old-only parents.
fn assignment_value(
    name: &str,
    language: Language,
    template: &str,
    rhs: &str,
) -> (String, usize, usize) {
    let source = template.replace("RHS", rhs);
    let files = BTreeMap::from([(
        name.to_string(),
        ParsedFile::parse(name, &source, language).unwrap(),
    )]);
    let parsed = &files[name];
    let statement = format!("audit_sink = {rhs}");
    let statement = if source.contains(&statement) {
        statement
    } else {
        format!("auditSink = {rhs}")
    };
    let target = statement.split(' ').next().unwrap();
    let base = parsed.source.find(&statement).expect("statement");
    let detector = (base, base + target.len());
    let value_start = base + statement.len() - rhs.len();
    let destination = (value_start, value_start + rhs.len());
    let line = parsed.source[..base].matches('\n').count() + 1;
    let kind = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(destination.0, destination.1)
        .map(|n| n.kind().to_string())
        .unwrap();
    let visit = Visit {
        round: 0,
        file: name.into(),
        line,
        family: Family::Configured,
        tag: Tag::Name("=auditSink".into()),
        detector: Some(detector),
        path: Some((0, Some(0))),
        operand: Some(destination),
        guard: Vec::new(),
    };
    let observation = Observation {
        rounds: vec![Vec::new()],
        visits: vec![visit],
    };
    let children = pending_children(&observation, &files);
    let census = join(
        &[Admission {
            input: "fixture".into(),
            variant: "baseline".into(),
            file: name.into(),
            line,
            category: "taint_sink".into(),
            severity: "warning".into(),
        }],
        &observation,
        &children,
        &files,
    );
    assert_eq!(census.count("parents.located"), 1, "{name} {rhs}");
    (
        kind,
        children.len(),
        census.count("parents.old_only.reason.unreached"),
    )
}

/// Node kinds that name a read in some grammar but are not on `READ_KINDS`: an edge destination
/// exactly on such a node is classified `NotRead`, gives no child, and leaves its parent
/// unreached. Each row has a control with a plain identifier on the right-hand side, which gives
/// a pending child (and so no unreached parent). These are recall limits of the pin census, not
/// of the engine; they are pinned so that widening `READ_KINDS` is a deliberate change.
#[test]
fn limit_these_node_kinds_are_not_read_kinds() {
    // (file, language, template with RHS, the read kind, the control value)
    let rows = [
        (
            "A.java",
            Language::Java,
            "class A {\n  Object auditSink;\n  void f(Input input, Object v) {\n    auditSink = RHS;\n  }\n}\n",
            "input.value",
            "field_access",
            "v",
        ),
        (
            "a.rs",
            Language::Rust,
            "fn f(&self, v: i32) {\n    audit_sink = RHS;\n}\n",
            "self",
            "self",
            "v",
        ),
        (
            "a.rs",
            Language::Rust,
            "fn f(v: i32) {\n    audit_sink = RHS;\n}\n",
            "ns::value",
            "scoped_identifier",
            "v",
        ),
        (
            "a.cpp",
            Language::Cpp,
            "void f(int v) {\n  auditSink = RHS;\n}\n",
            "ns::value",
            "qualified_identifier",
            "v",
        ),
    ];
    for (name, language, template, rhs, kind, control) in rows {
        let label = format!("{name} {kind}");
        assert!(
            !READ_KINDS.contains(&kind),
            "{label}: kind is on READ_KINDS"
        );
        let (found, children, unreached) = assignment_value(name, language, template, rhs);
        assert_eq!(found, kind, "{label}: the destination is not on this kind");
        assert_eq!((children, unreached), (0, 1), "{label}");

        let (found, children, unreached) = assignment_value(name, language, template, control);
        assert!(READ_KINDS.contains(&found.as_str()), "{label}: {found}");
        assert_eq!((children, unreached), (1, 0), "{label} control");
    }
}
