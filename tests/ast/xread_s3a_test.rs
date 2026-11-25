//! Same test overlay on the S3a base (3539d59a) and the S3a candidate. Accumulate all failing IDs.
use super::*;
use prism::ast::AssignmentSpanRoute as Route;
use prism::call_graph::c::macro_census::CMacroCensus;

#[test]
fn xread_s3a_all_assigned_rows() {
    let allocation = staging::lock("slice_allocation.json");
    let baseline = staging::lock("positions_baseline.json");
    let policy = Policy::load();
    let mut checked = [BTreeSet::new(), BTreeSet::new()];
    let mut failures = BTreeSet::new();
    for (fixture, group) in by_fixture(&positions()) {
        let assigned: Vec<_> = group
            .into_iter()
            .filter(|r| allocation["allocations"][s(&r["id"])] == "S3a")
            .collect();
        if assigned.is_empty() {
            continue;
        }
        let path = dir().join(&fixture).with_extension("java");
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, Language::Java).unwrap();
        let census = CMacroCensus::of_file(&p);
        for (index, route) in [Route::Manual, Route::Query].into_iter().enumerate() {
            for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
                let (lo, hi) = p.node_line_range(&owner);
                let observation =
                    p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
                let spans: Spans = observation
                    .iter()
                    .map(|c| (c.span.start_byte, c.span.end_byte, c.span.path.to_string()))
                    .collect();
                for &r in &assigned {
                    if owner.start_byte() > r["start"].as_u64().unwrap() as usize
                        || owner.end_byte() < r["end"].as_u64().unwrap() as usize
                    {
                        continue;
                    }
                    let id = s(&r["id"]);
                    checked[index].insert(id.to_owned());
                    let mut row = r.clone();
                    row["bindings"] = baseline["rows"][id]["bindings"].clone();
                    let exact = observation
                        .iter()
                        .filter(|c| {
                            c.span.start_byte as u64 == r["start"].as_u64().unwrap()
                                && c.span.end_byte as u64 == r["end"].as_u64().unwrap()
                                && c.span.path.to_string() == s(&r["text"])
                        })
                        .count();
                    if exact != 1 || !holds(&spans, &row, expected_after(&policy, r).unwrap()) {
                        failures.insert(format!(
                            "{id} {route:?} {}..{}",
                            owner.start_byte(),
                            owner.end_byte()
                        ));
                    }
                }
            }
        }
    }
    assert_eq!(checked[0], checked[1]);
    assert_eq!(checked[0].len(), 16);
    assert!(
        failures.is_empty(),
        "S3a failures:\n{}",
        failures.into_iter().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn xread_s3a_negative_positions() {
    for (fixture, bytes) in [
        ("w40_later_uninitialised_declarator", &[63][..]),
        ("w49_var_lambda_parameter", &[166][..]),
        ("w46_pattern_variable_comparison", &[121][..]),
        ("p22_pattern_variable", &[244, 487][..]),
    ] {
        let path = dir().join("java").join(fixture).with_extension("java");
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, Language::Java).unwrap();
        let census = CMacroCensus::of_file(&p);
        for route in [Route::Manual, Route::Query] {
            for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
                let (lo, hi) = p.node_line_range(&owner);
                let observed =
                    p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
                assert!(observed.removed.is_empty());
                assert!(observed
                    .iter()
                    .filter(|c| bytes.contains(&c.span.start_byte))
                    .all(|c| c.rule_id == "legacy"));
            }
        }
    }
}

// Inspect named gain bytes through the public observation API. Each case
// uses unique declaration spellings and runs both producer routes.
fn check_owner_names(p: &ParsedFile, owner: tree_sitter::Node<'_>, names: &[(&str, bool)]) {
    let (lo, hi) = p.node_line_range(&owner);
    let lines = (lo..=hi).collect();
    for route in [Route::Manual, Route::Query] {
        let result =
            p.observe_assignment_lvalue_spans(&owner, &lines, route, &CMacroCensus::of_file(p));
        assert!(result.removed.is_empty());
        for &(name, expected) in names {
            let start = p.source.find(name).unwrap();
            let count = result
                .iter()
                .filter(|c| {
                    c.baseline_id.emitter == "java.declared-name"
                        && c.span.start_byte == start
                        && c.span.end_byte == start + name.len()
                        && c.span.path.to_string() == name
                })
                .count();
            assert_eq!(
                count,
                usize::from(expected),
                "{name} {route:?} {:?}",
                owner.byte_range()
            );
        }
    }
}

#[test]
fn xread_s3a_anonymous_method_later_local_in_three_owners() {
    let raw = "class T { void outer(){ new T(){ void inner(){ int a=1, later=2; } }; } }";
    let p = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    let owners = p.all_functions();
    let names: BTreeSet<_> = owners
        .iter()
        .map(|n| p.node_text(&n.child_by_field_name("name").unwrap()))
        .collect();
    assert_eq!(names, ["inner", "outer"].into_iter().collect());
    for owner in std::iter::once(p.tree.root_node()).chain(owners) {
        check_owner_names(&p, owner, &[("later", true)]);
    }
}

#[test]
fn xread_s3a_varargs_and_declaration_parents() {
    let raw = "class T { T(int... ctorArg=42){ int a=1, ctorLocal=2; }
        void m(int... methodArg=42){ int a=1, methodLocal=2; }
        void f(int... plainArg){ F x=(int... lambdaArg=42) -> { int a=1, nestedLocal=2; }; } }
        interface I { int first=1, constantName=2; }";
    let p = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    assert!(!p.tree.root_node().has_error());
    let names = [
        ("ctorArg", false),
        ("methodArg", false),
        ("plainArg", false),
        ("lambdaArg", false),
        ("ctorLocal", true),
        ("methodLocal", true),
        ("nestedLocal", true),
        ("constantName", true),
    ];
    for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
        let local: Vec<_> = names
            .iter()
            .copied()
            .filter(|(name, _)| p.node_text(&owner).contains(*name))
            .collect();
        check_owner_names(&p, owner, &local);
    }
}

#[test]
fn xread_s3a_damaged_siblings_underscore_and_error_subtree() {
    for (raw, names) in [
        ("interface I { int broken=, damaged=2; int a=1, clean=2; }", vec![("damaged", false), ("clean", true)]),
        ("class T { void f(){ int a=1, bad=; int c=1, clean=2; } }", vec![("bad", false), ("clean", true)]),
        // The LIFO walk visits the damage first here. Breaking there would lose clean.
        ("class T { void f(){ int c=1, clean=2; int a=1, bad=; } }", vec![("clean", true), ("bad", false)]),
        ("class T { void f(){ int _=1, clean=2; } }", vec![("_", false), ("clean", true)]),
        ("class T { void f(){ int a=1, _=2, clean=3; } }", vec![("_", false), ("clean", true)]),
        ("class T { void f(){ new T(){void g(){int a=1, hidden=2;}} catch(Exception e){} int c=1,clean=2; }}",
         vec![("hidden", false), ("clean", true)]),
    ] {
        let p = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
        if let Some(i) = raw.find("hidden") {
            let name = p.tree.root_node().descendant_for_byte_range(i, i+6).unwrap();
            assert!(std::iter::successors(Some(name), |n| n.parent()).any(|n| n.is_error()));
        }
        check_owner_names(&p, p.tree.root_node(), &names);
    }
}

#[test]
fn xread_s3a_loop_carried_kill_witnesses() {
    use prism::cpg::{FlowConfidence, FlowDoubt};
    use prism::data_flow::DataFlowGraph;

    // #875 / decision 23. The for header replays its one-time initializer.
    // In the nested loop the if header has the inner back edge (7 -> 5),
    // but the then-arm write exits to b.add (9 -> 14). Its only CFG route
    // to the next inner read crosses the outer declaration on line 4.
    // The final loop genuinely redeclares its local before the next read.
    let cases = [
        (
            "class T {
          String f(BitSet bits) {
            char[] result = new char[bits.cardinality()];
            for (int j=0, c=bits.nextSetBit(0); j<result.length; ++j) {
              result[j] = (char) c;
              c = bits.nextSetBit(c + 1);
            }
            return new String(result);
          }
        }",
            "c",
            6,
            5,
            4,
        ),
        (
            "class T {
          void f(Iter it, Builder b) {
            while (it.hasNext()) {
              Range range = it.next();
              while (it.hasNext()) {
                Range nextRange = it.peek();
                if (range.isConnected(nextRange)) {
                  check(range.intersection(nextRange));
                  range = range.span(it.next());
                } else {
                  break;
                }
              }
              b.add(range);
            }
          }
        }",
            "range",
            9,
            7,
            4,
        ),
        // The trailing call joins both arms before the loop back-edge to line 3.
        (
            "class T {
          void f(Iter it) {
            while (it.hasNext()) {
              String line = it.next().trim();
              if (matches(line)) {
                line = line.substring(1);
              }
              consume(line);
            }
          }
        }",
            "line",
            6,
            5,
            4,
        ),
    ];
    for (raw, name, from, to, kill_line) in cases {
        let file = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
        let graph = DataFlowGraph::build(&BTreeMap::from([("T.java".into(), file)]));
        let labels: Vec<_> = graph
            .labels()
            .filter_map(|(edge, label)| {
                (edge.from.path.base == name
                    && edge.to.path.base == name
                    && edge.from.line == from
                    && edge.to.line == to)
                    .then_some(label)
            })
            .collect();
        assert_eq!(
            labels,
            [FlowConfidence::NameOnly(FlowDoubt::Killed { kill_line })],
            "{name}"
        );
    }
}
