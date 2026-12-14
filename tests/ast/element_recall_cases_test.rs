//! Further I2 cases (lane 10): chained stores, mixed arguments, shadowing, a baseline gap and the
//! limit counters. Same conventions as `element_recall_publish_test.rs`.
use crate::common::element_recall::*;
use serde_json::json;

const DA: (&str, &str) = (r#"d["a"] = t"#, r#"d["a"]"#);

#[test]
fn chained_assignment_stores_are_each_a_source() {
    let src = "def case(t):\n    d = {}\n    e = {}\n    a = d[\"k\"] = t\n    d[\"x\"] = e[\"y\"] = t\n    sink(d)\n    sink(e)\n";
    let parallel = "def case(t, x):\n    d = {}\n    d, d[\"k\"] = x, t\n    sink(d)\n";
    let b = build(&[("case.py", src)]);
    assert!(
        element(build(&[("case.py", parallel)]).cpg()).is_empty(),
        "control: tuple targets"
    );
    assert!(
        ordinary(b.cpg()).iter().all(|e| e.label == "exact"),
        "control: ordinary edges"
    );
    let expected = sorted(vec![
        pair(src, (r#"a = d["k"] = t"#, r#"d["k"]"#), ("sink(d)", "d")),
        pair(src, (r#"d["x"] = e"#, r#"d["x"]"#), ("sink(d)", "d")),
        pair(src, (r#"e["y"] = t"#, r#"e["y"]"#), ("sink(e)", "e")),
    ]);
    assert_eq!(
        element(b.cpg()),
        expected,
        "new: each indexed target of a chain is its own W"
    );
}

#[test]
fn mixed_arguments_bind_each_store_to_its_own_argument_only() {
    let src = "def case(t, u):\n    d = {}\n    e = {}\n    d[\"a\"] = t\n    e[\"b\"] = u\n    take(d, e)\n";
    let b = build(&[("case.py", src)]);
    let args = ordinary(b.cpg())
        .into_iter()
        .filter(|e| e.to.bytes[0] >= src.find("take").unwrap());
    assert_eq!(
        args.filter(|e| e.label == "exact").count(),
        2,
        "control: legacy exact argument edges"
    );
    let expected = sorted(vec![
        pair(src, DA, ("take(d, e)", "d")),
        pair(src, (r#"e["b"] = u"#, r#"e["b"]"#), ("take(d, e)", "e")),
    ]);
    assert_eq!(
        element(b.cpg()),
        expected,
        "new: no store reaches the other argument"
    );
}

#[test]
fn shadowed_owner_and_baseline_gap_keep_their_observations() {
    let shadow = "def case(t):\n    d = {}\n    d[\"a\"] = t\n    def inner(d):\n        sink(d)\n    inner(d)\n    sink(d)\n    f = lambda d: sink(d)\n";
    let gap = "def case(t):\n    d = {\"a\": C()}\n    d[\"a\"] = C()\n    d[\"a\"].c = t\n    d[\"a\"].c = \"clean\"\n    sink(d[\"a\"].c)\n    sink(d)\n\nclass C:\n    c = \"s0\"\n";
    let (s, g) = (build(&[("case.py", shadow)]), build(&[("case.py", gap)]));
    let fenced = [
        find(shadow, "sink(d)\n    inner", "d")[0],
        find(shadow, "lambda d: sink(d)", "d")[0],
    ];
    assert!(
        element(s.cpg())
            .iter()
            .all(|e| !fenced.contains(&e.to.bytes[0])),
        "control: fenced"
    );
    let labels = |b: &Built| {
        (
            stats(b.cpg())["dfg_label_exact"].clone(),
            stats(b.cpg())["dfg_label_nameonly_killed"].clone(),
        )
    };
    assert_eq!(
        labels(&g),
        (json!(9), json!(3)),
        "control: baseline-gap labels"
    );
    let expected = sorted(vec![
        pair(shadow, DA, ("    inner(d)\n", "d")),
        pair(shadow, DA, ("    sink(d)\n    f", "d")),
    ]);
    assert_eq!(
        element(s.cpg()),
        expected,
        "new: only the outer reads of a shadowed name"
    );
    let store = (r#"d["a"] = C()"#, r#"d["a"]"#);
    assert_eq!(
        element(g.cpg()),
        vec![pair(gap, store, ("sink(d)\n", "d"))],
        "new: gap, one pair"
    );
    assert_eq!(
        labels(&g),
        (json!(9), json!(3)),
        "new: baseline-gap labels unchanged"
    );
}

#[test]
fn element_recall_limit_counters_use_the_ledger_units() {
    let dir = format!(
        "{}/tests/data/subscript_matrix/cases",
        env!("CARGO_MANIFEST_DIR")
    );
    // Fan-in 9 drops the whole read, 257 edges drop the owner, equality passes both limits.
    let rows = [
        ("Q09.fanin-8.py", [9, 9, 0, 0, 0, 0, 9, 0, 0]),
        ("Q09.fanin-9.py", [10, 10, 0, 0, 1, 0, 1, 0, 0]),
        ("Q10.owner-256.py", [257, 256, 0, 0, 0, 0, 257, 0, 0]),
        ("Q10.owner-257.py", [258, 257, 0, 0, 0, 1, 1, 0, 0]),
    ];
    for (name, want) in rows {
        let src = std::fs::read_to_string(format!("{dir}/{name}")).unwrap();
        let b = build(&[("case.py", &src)]);
        assert!(
            only_weak(&element(b.cpg())),
            "control: only weak element edges in {name}"
        );
        assert_eq!(counters(&stats(b.cpg())), ledger(want), "new: {name}");
        assert_eq!(
            element(b.cpg()).len() as u64,
            want[6],
            "new: edges of {name}"
        );
    }
}
