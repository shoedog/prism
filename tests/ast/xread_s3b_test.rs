//! Same test overlay on the S3b base (96e33778) and the S3b candidate. Accumulate all failing IDs.
use super::*;
use prism::ast::AssignmentSpanRoute as Route;
use prism::call_graph::c::macro_census::CMacroCensus;

fn assert_array_owner_multisets(raw: &str, expected: &[(&str, &[&str])]) {
    let p = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    assert!(!p.tree.root_node().has_error());
    let census = CMacroCensus::of_file(&p);
    let want: BTreeMap<_, _> = expected
        .iter()
        .map(|&(owner, fragments)| {
            let mut spans: Vec<_> = fragments
                .iter()
                .map(|&fragment| {
                    let start = raw.find(fragment).unwrap();
                    (start, start + fragment.len())
                })
                .collect();
            spans.sort_unstable();
            (owner, spans)
        })
        .collect();
    let mut failures = Vec::new();
    for route in [Route::Manual, Route::Query] {
        let mut got = BTreeMap::new();
        for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
            let name = owner
                .child_by_field_name("name")
                .map_or("<root>", |n| p.node_text(&n));
            let (lo, hi) = p.node_line_range(&owner);
            let obs =
                p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
            let mut spans: Vec<_> = obs
                .iter()
                .filter(|c| c.span.path.to_string() == "a[]")
                .map(|c| (c.span.start_byte, c.span.end_byte))
                .collect();
            spans.sort_unstable();
            assert!(got.insert(name, spans).is_none(), "{name}");
        }
        if got != want {
            failures.push(format!("{route:?}: got {got:?}; expected {want:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn xread_s3b_w1_preserves_write_owner_multisets() {
    let raw = "class T {
        void outer(int[] a, int i) {
            Object callback = new Object() {
                void run() {
                    a[0]++;
                    a[2] += 1;
                    a[3] = i;
                }
            };
            int binary = a[5]++ + 1;
            int colon = switch (i) { default: a[6]++; yield 0; };
            int masked = a[(a[7] = 1)];
            int trivia = a[(a /*receiver*/ [8] = 1)];
            int ternary = a[9] > 0 ? a[10]++ : 0;
            int prefix = a[(++ /*operator*/ (a[12]))];
        }
    }";
    let wide_and_narrow = &[
        "a[0]++;",
        "a[2] += 1;",
        "a[2]",
        "a[3] = i;",
        "a[3]",
        "a[5]++ + 1",
        "a[6]++;",
        "a[(a[7] = 1)]",
        "a[7]",
        "a[(a /*receiver*/ [8] = 1)]",
        "a[9] > 0 ? a[10]++ : 0",
        "a[(++ /*operator*/ (a[12]))]",
    ];
    assert_array_owner_multisets(
        raw,
        &[
            ("<root>", wide_and_narrow),
            ("outer", wide_and_narrow),
            ("run", &["a[2]", "a[3]"]),
        ],
    );
}

#[test]
fn xread_s3b_w1_preserves_prefix_header_and_opaque_initializer_controls() {
    let raw = "class T {
        void outer(int[] a, int i) {
            Object callback = new Object() {
                void run() {
                    -- /*operator*/ a[1];
                    for (; i < 2; a[4]++) {}
                }
            };
            Object opaque = new Object() {
                void call() {
                    a[13] = box.value;
                }
            };
        }
    }";
    let expected = &["a[1]", "a[4]++", "a[13]"];
    assert_array_owner_multisets(
        raw,
        &[
            ("<root>", expected),
            ("outer", expected),
            ("run", &[]),
            ("call", &["a[13]"]),
        ],
    );
}

#[test]
fn xread_s3b_w1_removes_reads_of_other_storage_paths() {
    let raw = "class T {
        void f(int[] a, int[] b, int i) {
            int updatedIndex = a[i++] + 1;
            int pure = a[0];
            int differentArray = a[(b[0] = 1)];
        }
    }";
    let p = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    assert!(!p.tree.root_node().has_error());
    let census = CMacroCensus::of_file(&p);
    for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
        let (lo, hi) = p.node_line_range(&owner);
        for route in [Route::Manual, Route::Query] {
            let obs =
                p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
            assert!(!obs.iter().any(|c| c.span.path.to_string() == "a[]"));
            for fragment in ["a[i++] + 1", "a[0]", "a[(b[0] = 1)]"] {
                let start = raw.find(fragment).unwrap();
                assert_eq!(
                    obs.removed
                        .iter()
                        .filter(|c| c.span.start_byte == start
                            && c.span.end_byte == start + fragment.len()
                            && c.span.path.to_string() == "a[]")
                        .count(),
                    1,
                    "{route:?} {fragment}"
                );
            }
            let store = raw.find("b[0]").unwrap();
            assert_eq!(
                obs.iter()
                    .filter(|c| c.span.start_byte == store
                        && c.span.end_byte == store + "b[0]".len()
                        && c.span.path.to_string() == "b[]")
                    .count(),
                1
            );
        }
    }
}

#[test]
fn xread_s3b_all_assigned_rows() {
    let allocation = staging::lock("slice_allocation.json");
    let baseline = staging::lock("positions_baseline.json");
    let policy = Policy::load();
    let mut checked = [BTreeSet::new(), BTreeSet::new()];
    let mut failures = BTreeSet::new();
    for (fixture, group) in by_fixture(&positions()) {
        let assigned: Vec<_> = group
            .into_iter()
            .filter(|r| allocation["allocations"][s(&r["id"])] == "S3b")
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
                    if !holds(&spans, &row, expected_after(&policy, r).unwrap()) {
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
    assert_eq!(checked[0].len(), 53);
    assert!(
        failures.is_empty(),
        "S3b failures:\n{}",
        failures.into_iter().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn xread_s3b_w50_keeps_local_and_removes_inherited_reads_in_each_owner() {
    let raw = include_str!("../fixtures/dfg_xread/java/w50_anonymous_class_method_body.java");
    let p = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    let mut owners = BTreeSet::new();
    for owner in p.all_functions() {
        let name = p.node_text(&owner.child_by_field_name("name").unwrap());
        owners.insert(name);
        let (lo, hi) = p.node_line_range(&owner);
        for route in [Route::Manual, Route::Query] {
            let obs = p.observe_assignment_lvalue_spans(
                &owner,
                &(lo..=hi).collect(),
                route,
                &CMacroCensus::of_file(&p),
            );
            // S3b preserves represented writes, including the inherited exact local.
            let count = if name == "m" { 1 } else { 2 };
            assert_eq!(
                obs.iter().filter(|c| c.span.start_byte == 170).count(),
                count
            );
            for start in [174, 178] {
                assert!(!obs.iter().any(|c| c.span.start_byte == start));
                assert_eq!(
                    obs.removed
                        .iter()
                        .filter(|c| c.span.start_byte == start)
                        .count(),
                    count
                );
            }
        }
    }
    assert_eq!(owners, ["f", "m"].into_iter().collect());
}

#[test]
fn xread_s3b_assignments_shadowing_and_declarator_dimensions() {
    let raw = "class T { int x; void f(int r) {
        int a[] = { r }; int q = (x = r);
        int b = (this.x = r); { int x = r; int c = (x = r); }
        F lambda = (/*parameter*/ int arg) -> arg + r;
    } }";
    let p = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    let owner = p.all_functions()[0];
    for route in [Route::Manual, Route::Query] {
        let obs = p.observe_assignment_lvalue_spans(
            &owner,
            &(1..=5).collect(),
            route,
            &CMacroCensus::of_file(&p),
        );
        for target in ["(x = r)", "(this.x = r)"] {
            for (i, _) in raw.match_indices(target) {
                assert!(obs.iter().any(|c| c.span.start_byte == i + 1
                    && c.span.end_byte == i + target.find(" =").unwrap()));
            }
        }
        let array = raw.find("a[]").unwrap();
        assert!(obs.iter().any(|c| c.span.start_byte == array
            && c.span.end_byte == array + 1
            && c.span.path.to_string() == "a"));
        assert!(!obs.iter().any(|c| c.span.path.to_string() == "a[]"));
        assert!(!obs
            .iter()
            .any(|c| ["r", "arg"].contains(&c.span.path.base.as_str())));
    }
}

#[test]
fn xread_s3b_p10_same_line_carrier() {
    use prism::cpg::FlowConfidence;
    use prism::data_flow::DataFlowGraph;

    let raw = "class T {
  void f() {
    int w = 1;
    Object o = new Object() {
      void g() {
        int a = 0, w = 3;
        use(w);
      }
    };
    use(w);
  }
}
";
    let file = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    let graph = DataFlowGraph::build(&BTreeMap::from([("T.java".into(), file)]));
    let labels: Vec<_> = graph
        .labels()
        .filter_map(|(edge, label)| {
            (edge.from.path.base == "w"
                && edge.to.path.base == "w"
                && edge.from.line == 6
                && edge.to.line == 7)
                .then_some(label)
        })
        .collect();
    eprintln!("Sonnet p10 w@6 -> w@7 labels {labels:?}");
    // The two labels are not a carrier: S3b removes the line-7 read-as-def
    // (base 7 -> 3/6/10). They come from two owners. The anonymous method g
    // records w@6 -> w@7 Exact, and the enclosing owner f also sees g's
    // local (the enclosing-owner scope leak, Sonnet S3a residual 4; S3b adds
    // no ownership model). The named-class control below gives one Exact.
    assert_eq!(
        labels,
        [
            FlowConfidence::NameOnly(prism::cpg::FlowDoubt::SameLine),
            FlowConfidence::Exact
        ],
        "Sonnet p10 w@6 -> w@7"
    );
    let named = "class T {
  void f() {
    int w = 1;
    use(w);
  }
}
class G {
  void g() {
    int a = 0, w = 3;
    use(w);
  }
}
";
    let file = ParsedFile::parse("T.java", named, Language::Java).unwrap();
    let graph = DataFlowGraph::build(&BTreeMap::from([("T.java".into(), file)]));
    let labels: Vec<_> = graph
        .labels()
        .filter_map(|(edge, label)| {
            (edge.from.path.base == "w"
                && edge.to.path.base == "w"
                && edge.from.line == 9
                && edge.to.line == 10)
                .then_some(label)
        })
        .collect();
    assert_eq!(
        labels,
        [FlowConfidence::Exact],
        "named-class control w@9 -> w@10"
    );
}
