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
                .map(|c| {
                    assert_eq!(c.baseline_id.owner, (owner.start_byte(), owner.end_byte()));
                    (c.span.start_byte, c.span.end_byte)
                })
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
            int differentUpdate = a[b[0]++];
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
            for fragment in ["a[i++] + 1", "a[0]", "a[(b[0] = 1)]", "a[b[0]++]"] {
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
    let observations: Vec<_> = graph
        .labels()
        .filter(|(edge, _)| {
            edge.from.path.to_string() == "w"
                && edge.to.path.to_string() == "w"
                && edge.from.line == 6
                && edge.to.line == 7
        })
        .map(|(edge, label)| {
            (
                (
                    edge.from.function.as_str(),
                    edge.from.function_start_line,
                    edge.from.start_byte,
                    edge.from.end_byte,
                ),
                (
                    edge.to.function.as_str(),
                    edge.to.function_start_line,
                    edge.to.start_byte,
                    edge.to.end_byte,
                ),
                label,
            )
        })
        .collect();
    eprintln!("Sonnet p10 w@6 -> w@7 owners, bytes and labels {observations:?}");
    // The enclosing method also sees g's local. The named-class control has one owner.
    assert_eq!(
        observations,
        [
            (
                ("f", 2, 104, 105),
                ("f", 2, 123, 124),
                FlowConfidence::NameOnly(prism::cpg::FlowDoubt::SameLine)
            ),
            (
                ("g", 5, 104, 105),
                ("g", 5, 123, 124),
                FlowConfidence::Exact
            ),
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
                .then_some((
                    edge.from.function.as_str(),
                    edge.from.function_start_line,
                    edge.to.function.as_str(),
                    edge.to.function_start_line,
                    label,
                ))
        })
        .collect();
    assert_eq!(
        labels,
        [("g", 8, "g", 8, FlowConfidence::Exact)],
        "named-class control w@9 -> w@10"
    );
}

/// The inherited Use can be a zero-width line anchor. Every target line below
/// contains exactly one occurrence of the tested name, including in that case.
fn assert_pinned_exact(
    raw: &str,
    name: &str,
    owner: &str,
    owner_line: usize,
    def_line: usize,
    use_line: usize,
    line_anchor: bool,
) {
    use prism::cpg::FlowConfidence;
    use prism::data_flow::{DataFlowGraph, VarAccessKind};

    let file = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    assert!(!file.tree.root_node().has_error());
    let graph = DataFlowGraph::build(&BTreeMap::from([("T.java".into(), file)]));
    let bytes = |line: usize, anchor: bool| {
        let offset: usize = raw.split_inclusive('\n').take(line - 1).map(str::len).sum();
        let text = raw.lines().nth(line - 1).unwrap();
        let token = offset + text.find(name).unwrap();
        if anchor {
            (offset, offset)
        } else {
            (token, token + name.len())
        }
    };
    let observed: Vec<_> = graph
        .labels()
        .filter_map(|(edge, label)| {
            let (from, to) = (edge.from, edge.to);
            (from.function == owner
                && to.function == owner
                && from.function_start_line == owner_line
                && to.function_start_line == owner_line
                && from.kind == VarAccessKind::Def
                && to.kind == VarAccessKind::Use
                && from.path.to_string() == name
                && to.path.to_string() == name
                && from.line == def_line
                && to.line == use_line)
                .then_some((
                    (from.start_byte, from.end_byte),
                    (to.start_byte, to.end_byte),
                    label,
                ))
        })
        .collect();
    assert_eq!(
        observed,
        [(
            bytes(def_line, false),
            bytes(use_line, line_anchor),
            FlowConfidence::Exact
        )]
    );
}

#[test]
fn xread_s3b_decision26_array_member() {
    // Decision 26. The member of array cannot read the local accumulator.
    let raw = "class T {
  int f(int[] array) {
    int length = 3;
    int copy = length + 1;
    return array.length;
  }
}
";
    assert_pinned_exact(raw, "length", "f", 2, 3, 5, true);
}

#[test]
fn xread_s3b_decision26_callee() {
    // Decision 26. The invocation reads no value from the local named min.
    let raw = "class T {
  int min() { return 0; }
  int f() {
    int min = 3;
    int copy = min + 1;
    return min();
  }
}
";
    assert_pinned_exact(raw, "min", "f", 3, 4, 6, false);
}

#[test]
fn xread_s3b_decision26_plain_store() {
    // Decision 26. A plain store overwrites the old value without reading it.
    let raw = "class T {
  void f() {
    int x = 1;
    int copy = x + 1;
    x = 0;
  }
}
";
    assert_pinned_exact(raw, "x", "f", 2, 3, 5, true);
}

#[test]
fn xread_s3b_decision26_nested_formal() {
    // Decision 26. The loader declares its own formal inside the enclosing owner.
    let raw = "class T {
  void f() {
    int key = 1;
    int copy = key + 1;
    Object loader = new Object() {
      int load(int key) {
        return key;
      }
    };
  }
}
";
    assert_pinned_exact(raw, "key", "f", 2, 3, 6, true);
}

#[test]
fn xread_s3b_decision26_declaration_name() {
    // Decision 26. The uninitialized declaration on the next iteration reads no port.
    let raw = "class T {
  void f(boolean more) {
    while (more) {
      int port;
      port = 3;
      int copy = port + 1;
    }
  }
}
";
    assert_pinned_exact(raw, "port", "f", 2, 5, 4, true);
}

#[test]
fn xread_s3b_decision26_compulsory_update() {
    // Decision 26. The standalone increment always overwrites the compound assignment (#839).
    let raw = "class T {
  int f(int i) {
    i += 2;
    int copy = i + 1;
    i++;
    return i;
  }
}
";
    assert_pinned_exact(raw, "i", "f", 2, 3, 6, false);
}

#[test]
fn xread_s3b_decision27_unresolved_writes_keep_carrier_multisets() {
    let raw = "class T {
        int f(int[] a, boolean flag) {
            int cast = a[((int[])a)[0]++];
            int conditional = a[(flag ? a : a)[0]++];
            int assigned = a[(a = a)[0]++];
            int switched = a[(switch (0) { default: yield a; })[0]++];
            int compound = a[(((int[])a)[0] += 1)];
            int plain = a[(((int[])a)[0] = 1)];
            return cast;
        }
    }";
    let carriers = &[
        "a[((int[])a)[0]++]",
        "a[(flag ? a : a)[0]++]",
        "a[(a = a)[0]++]",
        "a[(switch (0) { default: yield a; })[0]++]",
        "a[(((int[])a)[0] += 1)]",
        "a[(((int[])a)[0] = 1)]",
    ];
    assert_array_owner_multisets(raw, &[("<root>", carriers), ("f", carriers)]);
}

#[test]
fn xread_s3b_decision27_exclusive_arms_after_initializer_removal() {
    // Decisions 26/27, #965. Removing the initializer read exposes a wrong
    // Exact between opposite arms of one invocation of StatsAccumulator.add.
    let raw = "class T {
  int count;
  double mean;
  void add(double value) {
    if (count == 0) {
      mean = value;
      if (value < 0) {
        count = 1;
      }
    } else {
      double delta = value - mean;
      mean += delta / count;
    }
  }
}
";
    assert_pinned_exact(raw, "mean", "add", 4, 6, 12, false);
}

#[test]
fn xread_s3b_decision27_exclusive_arms_inherited_control() {
    // #965. The base already gives Exact when no fabricated def intervenes.
    let raw = "class T {
  int count;
  double mean;
  void add(double value) {
    if (count == 0)
      mean = value;
    else
      mean += value / count;
  }
}
";
    assert_pinned_exact(raw, "mean", "add", 4, 6, 8, false);
}
