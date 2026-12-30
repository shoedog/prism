//! Exercise the real partial-hit route, retaining files through edits and deletion.
#[path = "../common/mod.rs"]
mod common;
use common::dfg_roundtrip::{cpg_bytes, lookup_indexes};
use common::*;
use prism::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};

#[test]
fn go_multi_return_cache_five_six_five() {
    // run returns the selected method's input. sixth.go alone adds or removes a possible owner.
    let caller = "package p\ntype I interface { M(string) string }\nfunc run(i I, in string) string {\n  out := i.M(in)\n  return out\n}\n";
    let methods = (0..5).fold(String::from("package p\n"), |mut source, i| {
        use std::fmt::Write;
        writeln!(
            source,
            "type A{i} struct{{}}\nfunc (A{i}) M(in string) string {{ return in }}"
        )
        .unwrap();
        source
    });
    let extra = "package p\ntype Extra struct{}\nfunc (Extra) M(in string) string { return in }\n";
    let parse = |path, src| ParsedFile::parse(path, src, Language::Go).unwrap();
    let mut files = BTreeMap::from([
        ("caller.go".to_owned(), parse("caller.go", caller)),
        ("methods.go".to_owned(), parse("methods.go", &methods)),
    ]);
    let cache = TempDir::new().unwrap();
    for (round, (sixth, expected)) in [("package p\n", 5), (extra, 0), ("package p\n", 5)]
        .into_iter()
        .enumerate()
    {
        files.insert("sixth.go".to_owned(), parse("sixth.go", sixth));
        let hashes = compute_file_hashes(
            &files
                .iter()
                .map(|(p, f)| (p.clone(), f.source.clone()))
                .collect(),
        );
        let cold = CodePropertyGraph::build(&files);
        let cached = match load_cache(&hashes, false, cache.path()) {
            CacheResult::Miss if round == 0 => None,
            CacheResult::PartialHit {
                cached_call_graph,
                cached_dfg,
                changed_files,
            } if round > 0 => {
                assert_eq!(changed_files, BTreeSet::from(["sixth.go".to_owned()]));
                Some(CodePropertyGraph::build_incremental(
                    cached_call_graph,
                    cached_dfg,
                    &changed_files,
                    &files,
                    None,
                ))
            }
            _ => panic!("expected only the first read to miss, then real partial hits"),
        };
        let assert_returns = |g: &CodePropertyGraph| {
            assert_eq!(
                g.return_flow_stats.return_flow_edges, expected,
                "wrong cap transition return-edge count"
            );
            let stats = serde_json::to_value(&g.return_flow_stats).unwrap();
            assert_eq!(
                stats["return_flow_skipped_go_target_limit"],
                usize::from(expected == 0)
            );
            let seed = g.nodes_at("methods.go", 3).into_iter().find(|&node| matches!(g.node(node), prism::cpg::CpgNode::Variable { access: prism::cpg::VarAccess::Use, path, .. } if path.base == "in")).unwrap();
            let result = g.nodes_at("caller.go", 4).into_iter().find(|&node| matches!(g.node(node), prism::cpg::CpgNode::Variable { access: prism::cpg::VarAccess::Def, path, .. } if path.base == "out")).unwrap();
            let view = prism::reasoning::order::AstOrderView::new(g, &files);
            let mode = prism::cpg::ReturnFlowMode::On;
            let primary = g.taint_trace_nodes_with_mode(&[seed], Some(&view), mode);
            let bypass = g.taint_trace_nodes_excluding_with_mode(
                &[seed],
                Some(&view),
                &BTreeSet::new(),
                mode,
            );
            for trace in [primary, bypass] {
                assert_eq!(
                    trace.frontier_by_root[&seed].contains(&result),
                    expected != 0
                );
                assert_eq!(!trace.go_return_hops.is_empty(), expected != 0);
            }
        };
        assert_returns(&cold);
        if let Some(incremental) = &cached {
            assert_returns(incremental);
            assert_eq!(incremental.return_flow_stats, cold.return_flow_stats);
        }
        let saved = cached.as_ref().unwrap_or(&cold);
        save_cache(saved, &hashes, false, cache.path()).unwrap();
        let CacheResult::Hit(full) = load_cache(&hashes, false, cache.path()) else {
            panic!("expected full cache hit")
        };
        assert_returns(&full);
        assert!(
            cpg_bytes(&full) == cpg_bytes(saved),
            "full cache payload changed"
        );
    }
}

#[test]
fn go_multi_return_cache_parallel_call_positions() {
    let caller = "package p\ntype I interface { M() string; N() string }\nfunc run(i I) string {\n  first, second := i.M(), i.N()\n  return first + second\n}\n";
    let methods = "package p\ntype A struct{}\ntype B struct{}\nfunc (A) M() string {\n v := \"first\"\n return v\n}\nfunc (B) M() string {\n v := \"alternate\"\n return v\n}\nfunc (A) N() string {\n v := \"second\"\n return v\n}\nfunc (B) N() string {\n v := \"other\"\n return v\n}\n";
    let parse = |path, src| ParsedFile::parse(path, src, Language::Go).unwrap();
    let mut files = BTreeMap::from([
        ("caller.go".to_owned(), parse("caller.go", caller)),
        ("methods.go".to_owned(), parse("methods.go", methods)),
    ]);
    let hashes = |files: &BTreeMap<String, ParsedFile>| {
        compute_file_hashes(
            &files
                .iter()
                .map(|(p, f)| (p.clone(), f.source.clone()))
                .collect(),
        )
    };
    let cache = TempDir::new().unwrap();
    let before = hashes(&files);
    assert!(matches!(
        load_cache(&before, false, cache.path()),
        CacheResult::Miss
    ));
    let cold = CodePropertyGraph::build(&files);
    save_cache(&cold, &before, false, cache.path()).unwrap();
    let CacheResult::Hit(full) = load_cache(&before, false, cache.path()) else {
        panic!("expected full cache hit");
    };
    let shifted = methods.replace("type A", "\ntype A");
    files.insert("methods.go".to_owned(), parse("methods.go", &shifted));
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&hashes(&files), false, cache.path())
    else {
        panic!("expected partial cache hit");
    };
    assert_eq!(changed_files, BTreeSet::from(["methods.go".to_owned()]));
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &files,
        None,
    );
    for (kind, graph, source) in [
        ("cold", cold, methods),
        ("full", full, methods),
        ("partial", partial, shifted.as_str()),
    ] {
        assert_eq!(
            graph.return_flow_stats.return_flow_edges, 4,
            "{kind}: return edge count"
        );
        let mut syntax = files.clone();
        syntax.insert("methods.go".to_owned(), parse("methods.go", source));
        let view = prism::reasoning::order::AstOrderView::new(&graph, &syntax);
        let results = ["first", "second"].map(|name| graph.nodes_at("caller.go", 4).into_iter().find(|&node| matches!(graph.node(node), prism::cpg::CpgNode::Variable { access: prism::cpg::VarAccess::Def, path, .. } if path.base == name)).unwrap());
        for (i, line) in [6, 10, 14, 18].into_iter().enumerate() {
            let line = line + usize::from(kind == "partial");
            let seed = graph
                .nodes_at("methods.go", line)
                .into_iter()
                .find(|&node| matches!(graph.node(node), prism::cpg::CpgNode::Variable { access: prism::cpg::VarAccess::Use, path, .. } if path.base == "v"))
                .unwrap();
            let trace = graph.taint_trace_nodes_with_mode(
                &[seed],
                Some(&view),
                prism::cpg::ReturnFlowMode::On,
            );
            assert_eq!(
                trace.go_return_hops.contains_key(&(seed, results[i / 2])),
                true,
                "{kind}: no return from method on line {line}"
            );
            assert!(!trace.frontier_by_root[&seed].contains(&results[1 - i / 2]));
            assert!(trace.warnings.is_empty(), "{kind}: {:?}", trace.warnings);
        }
    }
}

fn transitions(mut files: BTreeMap<String, ParsedFile>) {
    assert!(files.len() > 1);
    let paths: Vec<_> = files.keys().cloned().collect();
    let mut current = CodePropertyGraph::build(&files);
    // Shift existing spans/lines near the top and add a function, retain all
    // companions, then delete a different file. Append-only edits miss stale spans.
    for (path, delete) in [(&paths[0], false), (&paths[1], true)] {
        let cache = TempDir::new().unwrap();
        let sources = files
            .iter()
            .map(|(p, f)| (p.clone(), f.source.clone()))
            .collect();
        let before = compute_file_hashes(&sources);
        save_cache(&current, &before, false, cache.path()).unwrap();
        if delete {
            files.remove(path);
        } else {
            let parsed = &files[path];
            let suffix = match parsed.language {
                Language::Python => "\ndef compaction_added(x):\n    y = x\n    return y\n",
                Language::C | Language::Cpp => {
                    "\nint compaction_added(int x) { int y = x; return y; }\n"
                }
                Language::Go => "\nfunc compaction_added(x int) int { y := x; return y }\n",
                Language::JavaScript | Language::TypeScript | Language::Tsx => {
                    "\nfunction compaction_added(x) { let y = x; return y; }\n"
                }
                Language::Java => {
                    "\nclass CompactionAdded { static int f(int x) { int y = x; return y; } }\n"
                }
                Language::Rust => "\nfn compaction_added(x: i32) -> i32 { let y = x; y }\n",
                Language::Lua => "\nlocal function compaction_added(x) local y = x; return y end\n",
                Language::Terraform => "\nlocals { compaction_added = 7 }\n",
                Language::Bash => "\ncompaction_added() { local y=$1; echo \"$y\"; }\n",
            };
            let prefix = match parsed.language {
                Language::Python | Language::Terraform | Language::Bash => "# shifted spans\n",
                Language::Lua => "-- shifted spans\n",
                _ => "// shifted spans\n",
            };
            // Keep an interpreter directive as the first line when present.
            let source = if parsed.source.starts_with("#!") {
                let (first, rest) = parsed.source.split_once('\n').unwrap();
                format!("{first}\n{prefix}{rest}{suffix}")
            } else {
                format!("{prefix}{}{suffix}", parsed.source)
            };
            files.insert(
                path.clone(),
                ParsedFile::parse(path, &source, parsed.language).unwrap(),
            );
        }
        let sources = files
            .iter()
            .map(|(p, f)| (p.clone(), f.source.clone()))
            .collect();
        let after = compute_file_hashes(&sources);
        let expected_changed = BTreeSet::from([path.clone()]);
        let (cg, dfg, changed) = if delete {
            // Cache policy rejects a changed file set. Still exercise deletion
            // through the public incremental builder using the pre-delete hit.
            assert!(matches!(
                load_cache(&after, false, cache.path()),
                CacheResult::Miss
            ));
            match load_cache(&before, false, cache.path()) {
                CacheResult::Hit(g) => (g.call_graph, g.dfg, expected_changed.clone()),
                _ => panic!("expected pre-delete hit"),
            }
        } else {
            match load_cache(&after, false, cache.path()) {
                CacheResult::PartialHit {
                    cached_call_graph,
                    cached_dfg,
                    changed_files,
                } => (cached_call_graph, cached_dfg, changed_files),
                _ => panic!("expected real PartialHit for edited {path}"),
            }
        };
        assert_eq!(changed, expected_changed);
        current = CodePropertyGraph::build_incremental(cg, dfg, &changed, &files, None);
        // The two authored transitions have a fixed expected file sequence:
        // editing the first file puts it last; deleting the second retains that order.
        let order = paths
            .iter()
            .skip(if delete { 2 } else { 1 })
            .chain(std::iter::once(&paths[0]));
        // One census read for the whole tree: a `build_with_census_files` call per file
        // recomputed it N times (~90% of this test's 130 s, #856).
        let mut singles: BTreeMap<_, _> =
            DataFlowGraph::build_each_file_with_census_files(&files, &files)
                .into_iter()
                .collect();
        let mut expected_edges = vec![];
        for file in order {
            expected_edges.extend(
                singles
                    .remove(file)
                    .unwrap()
                    .edges()
                    .iter()
                    .map(|e| e.to_owned()),
            );
        }
        let actual_edges: Vec<_> = current.dfg.edges().iter().map(|e| e.to_owned()).collect();
        // Per-file singleton builds read the Rust macro census from the whole tree
        // (`build_with_census_files`), as the assembled build does. They cannot see
        // sibling files for Go package fields, so they keep Go
        // receiver edges that the assembled repository refuses (a func-typed
        // field of the package, `go_package_fields`). The oracle is therefore
        // the singleton concatenation with only those edges removed, in place:
        // every other edge keeps its bytes and its order.
        let (mut kept, mut removed, mut at) = (vec![], vec![], 0);
        for edge in &expected_edges {
            if actual_edges.get(at) == Some(edge) {
                kept.push(edge.clone());
                at += 1;
            } else {
                removed.push(edge);
            }
        }
        assert_eq!(
            at,
            actual_edges.len(),
            "actual is not a subsequence of the singleton edges {path} delete={delete}"
        );
        assert_eq!(
            removed.len(),
            current.dfg_label_stats.dfg_recall_receiver_field_refused,
            "only refused receiver edges are removed {path} delete={delete}"
        );
        // Independent of the producer: each removed edge is a field write
        // reaching a whole-object use that is the receiver of `<use>.<name>(`
        // on its line, with `<name> func` declared in some Go file.
        for e in &removed {
            let go = |f: &str| f.ends_with(".go");
            assert!(go(&e.from.file) && go(&e.to.file), "{e:?} is not a Go edge");
            let (from, to) = (e.from.path.to_string(), e.to.path.to_string());
            assert!(
                from.len() > to.len() && from.starts_with(&format!("{to}.")),
                "removed edge is not field-write -> whole object: {from} -> {to}"
            );
            let source = &files[&e.to.file].source;
            let line = source.lines().nth(e.to.line - 1).unwrap_or_default();
            let call = format!("{to}.");
            let declared = line.match_indices(&call).any(|(i, _)| {
                let rest = &line[i + call.len()..];
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                !name.is_empty()
                    && rest[name.len()..].starts_with('(')
                    && files.iter().filter(|(f, _)| go(f)).any(|(_, f)| {
                        f.source.match_indices(name.as_str()).any(|(j, _)| {
                            let word_start = f.source[..j]
                                .chars()
                                .next_back()
                                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
                            let after = &f.source[j + name.len()..];
                            let spaced = after.trim_start_matches([' ', '\t']);
                            word_start && spaced.len() < after.len() && spaced.starts_with("func")
                        })
                    })
            });
            assert!(
                declared,
                "removed edge {from} -> {to} at {}:{} is not a func-field receiver pair",
                e.to.file, e.to.line
            );
        }
        assert_eq!(
            bincode::serialize(&kept).unwrap(),
            bincode::serialize(&actual_edges).unwrap(),
            "incremental ordered edge bytes {path} delete={delete}"
        );
        // The cold reference goes through the same assembly (and refusals).
        let cold = CodePropertyGraph::build(&files).dfg;
        let bindings = |g: &DataFlowGraph| {
            bincode::serialize(&(
                g.defs().map(|(k, v)| (k, v.to_vec())).collect::<Vec<_>>(),
                g.uses().map(|(k, v)| (k, v.to_vec())).collect::<Vec<_>>(),
                g.labels()
                    .map(|(e, c)| ((e.from, e.to), c))
                    .collect::<Vec<_>>(),
            ))
            .unwrap()
        };
        assert_eq!(
            bindings(&cold),
            bindings(&current.dfg),
            "incremental bindings/label representatives {path}"
        );
        assert!(current
            .dfg
            .edges()
            .iter()
            .all(|e| files.contains_key(&e.from.file) && files.contains_key(&e.to.file)));
        // Native cache roundtrip must preserve both payload and public lookup behavior.
        let cache = TempDir::new().unwrap();
        save_cache(&current, &after, false, cache.path()).unwrap();
        let CacheResult::Hit(reference) = load_cache(&after, false, cache.path()) else {
            panic!("expected incremental full hit")
        };
        assert!(
            cpg_bytes(&reference) == cpg_bytes(&current),
            "incremental payload {path} delete={delete}"
        );
        assert_eq!(
            lookup_indexes(&reference),
            lookup_indexes(&current),
            "incremental indexes {path}"
        );
    }
}
#[test]
fn partial_hit_multifile_edit_retain_delete() {
    prism::build_pool::install(|| {
        let mut count = 0;
        common::dfg_cases::visit(|name, files| {
            if files.len() > 1 {
                eprintln!("DFG_PARTIAL {name}: edit/retain, delete/retain");
                transitions(files);
                count += 1;
            }
        });
        assert!(count > 1, "multi-file fixture tree and generators must run");
        eprintln!(
            "DFG_PARTIAL {count} multi-file cases, {} transitions",
            count * 2
        );
    });
}
#[test]
fn partial_hit_javascript_exact_labels() {
    prism::build_pool::install(|| {
        let source = "function outer(value){sink(value);return sink(value);}\n";
        let files = ["a.js", "b.js", "retained.js"]
            .into_iter()
            .map(|p| {
                (
                    p.into(),
                    ParsedFile::parse(p, source, Language::JavaScript).unwrap(),
                )
            })
            .collect();
        transitions(files);
    });
}

/// `build_each_file_with_census_files` is `build_with_census_files` per file with the census
/// read once; the oracle in `partial_hit_multifile_edit_retain_delete` relies on that.
///
/// The comparison is over the serialized graph (spans, bindings, both label maps, per-file
/// statistics, counters and both census digests), not edge identities. The sample holds one Rust
/// file and one C file whose graph depends on a macro defined in ANOTHER file that is in the tree
/// but not in the sample, so a census read from the sample or a singleton instead of the whole
/// tree fails it through those files' edges as well as through the digests (#856).
#[test]
fn build_each_file_matches_per_file_builds_under_the_tree_census() {
    prism::build_pool::install(|| {
        let mut tree = None;
        common::dfg_cases::visit(|name, files| {
            if name == "fixture-tree" {
                tree = Some(files);
            }
        });
        let mut files = tree.unwrap();
        // A stride sample of the fixture tree, taken before the synthetic files exist.
        let mut sample: BTreeMap<_, _> = files
            .iter()
            .step_by(37)
            .map(|(p, f)| (p.clone(), f.clone()))
            .collect();
        // Cross-file macro users. The definitions (`xfile_macros/{a.rs,m.h}`) are in the tree but
        // NOT in the sample, so a census read from the sample or from the file alone does not know
        // them. Rust: with the definition `show!(x)` is an Allowed macro, `x = 2` dominates its
        // read and the `x = 1` pairs are pruned; without it the invocation is Refused and they are
        // kept. C: with `#define SHOW` the argument `x` escapes and the pairs are kept; without it
        // `SHOW(x)` is an ordinary call and they are pruned.
        let definers = [
            (
                "xfile_macros/a.rs",
                "macro_rules! show { ($e:expr) => { $e + 1 }; }\n",
                Language::Rust,
            ),
            (
                "xfile_macros/m.h",
                "#define SHOW(v) ((v) + 1)\n",
                Language::C,
            ),
        ];
        let users = [
            (
                "xfile_macros/b.rs",
                "fn f() -> i32 {\n    let mut x = 1;\n    x = 2;\n    let y = show!(x);\n    y\n}\n",
                Language::Rust,
            ),
            (
                "xfile_macros/c.c",
                "int f(void) {\n    int x = 1;\n    x = 2;\n    return SHOW(x);\n}\n",
                Language::C,
            ),
        ];
        for (path, src, lang) in definers.into_iter().chain(users) {
            files.insert(path.into(), ParsedFile::parse(path, src, lang).unwrap());
        }
        for (path, _, _) in users {
            sample.insert(path.into(), files[path].clone());
        }
        assert!(sample.len() > 20, "sample too small: {}", sample.len());
        let each = DataFlowGraph::build_each_file_with_census_files(&sample, &files);
        assert_eq!(
            each.iter().map(|(p, _)| p).collect::<Vec<_>>(),
            sample.keys().collect::<Vec<_>>(),
            "one graph per file, in path order"
        );
        let bytes = |g: &DataFlowGraph| bincode::serialize(g).unwrap();
        for (path, graph) in &each {
            let single = BTreeMap::from([(path.clone(), sample[path].clone())]);
            let reference = DataFlowGraph::build_with_census_files(&single, &files);
            assert!(
                bytes(graph) == bytes(&reference),
                "serialized graph differs from the per-file build for {path}"
            );
        }
        // Non-vacuity: for the macro users the tree census must matter, i.e. a census taken from
        // the file alone gives another graph.
        for path in ["xfile_macros/b.rs", "xfile_macros/c.c"] {
            let single = BTreeMap::from([(path.to_string(), sample[path].clone())]);
            let own_census = DataFlowGraph::build_with_census_files(&single, &single);
            let graph = &each.iter().find(|(p, _)| p == path).unwrap().1;
            let edges =
                |g: &DataFlowGraph| g.edges().iter().map(|e| e.to_owned()).collect::<Vec<_>>();
            let (tree_n, own_n) = (edges(graph).len(), edges(&own_census).len());
            // Rust: the Allowed macro lets the dominating write prune pairs (fewer edges); C: the
            // known macro escapes its argument (more edges).
            let expected = if path.ends_with(".rs") {
                tree_n < own_n
            } else {
                tree_n > own_n
            };
            assert!(
                expected,
                "{path}: the whole-tree census must change its edges ({tree_n} vs {own_n} with its own census), or the test cannot see a wrong census"
            );
        }
        assert!(
            each.iter().any(|(_, g)| !g.edges().is_empty()),
            "the sample must produce edges, or the comparison is vacuous"
        );
    });
}

#[test]
fn go_embedded_return_cache_five_six_five() {
    let caller = "package p\ntype I interface { M() string; Tag() }\ntype Wrapper struct{ I }\nfunc run(w Wrapper) string {\n    result := w.M()\n    return result\n}\n";
    let methods = "package p\ntype Direct struct{}\nfunc (Direct) Tag() {}\nfunc (Direct) M() string {\n    input := \"direct\"\n    return input\n}\n";
    let promoted = |i| {
        format!("type Extra{i} struct{{ I }}\nfunc (Extra{i}) M() string {{\n    input := \"extra\"\n    return input\n}}\n")
    };
    let methods = methods.to_owned() + &(0..4).map(promoted).collect::<String>();
    let parse = |path: &str, source: &str| ParsedFile::parse(path, source, Language::Go).unwrap();
    let mut files = BTreeMap::from([
        ("caller.go".to_owned(), parse("caller.go", caller)),
        ("methods.go".to_owned(), parse("methods.go", &methods)),
    ]);
    let cache = TempDir::new().unwrap();
    for (round, above_cap) in [false, true, false].into_iter().enumerate() {
        let sixth = if above_cap {
            promoted(4)
        } else {
            String::new()
        };
        files.insert(
            "sixth.go".to_owned(),
            parse("sixth.go", &format!("package p\n{sixth}")),
        );
        let hashes = compute_file_hashes(
            &files
                .iter()
                .map(|(path, file)| (path.clone(), file.source.clone()))
                .collect(),
        );
        let cold = CodePropertyGraph::build(&files);
        let saved = match load_cache(&hashes, false, cache.path()) {
            CacheResult::Miss if round == 0 => CodePropertyGraph::build(&files),
            CacheResult::PartialHit {
                cached_call_graph,
                cached_dfg,
                changed_files,
            } if round > 0 => {
                assert_eq!(changed_files, BTreeSet::from(["sixth.go".to_owned()]));
                CodePropertyGraph::build_incremental(
                    cached_call_graph,
                    cached_dfg,
                    &changed_files,
                    &files,
                    None,
                )
            }
            _ => panic!("expected a cache miss followed by partial hits"),
        };
        save_cache(&saved, &hashes, false, cache.path()).unwrap();
        let CacheResult::Hit(warm) = load_cache(&hashes, false, cache.path()) else {
            panic!("expected a full cache hit");
        };
        assert_eq!(cpg_bytes(&warm), cpg_bytes(&saved));
        for graph in [&cold, &saved, &warm] {
            let view = prism::reasoning::order::AstOrderView::new(graph, &files);
            let result = graph
                .nodes_at("caller.go", 5)
                .into_iter()
                .find(|&node| {
                    matches!(
                        graph.node(node),
                        prism::cpg::CpgNode::Variable {
                            access: prism::cpg::VarAccess::Def,
                            ..
                        }
                    )
                })
                .unwrap();
            for (line, additive) in [(5, false), (10, true)] {
                let seeds: Vec<_> = graph
                    .nodes_at("methods.go", line)
                    .into_iter()
                    .filter(|&node| {
                        matches!(graph.node(node), prism::cpg::CpgNode::Variable {
                            access: prism::cpg::VarAccess::Def, path, ..
                        } if path.base == "input")
                    })
                    .collect();
                assert_eq!(seeds.len(), 1);
                let trace = graph.taint_trace_nodes_with_mode(
                    &seeds,
                    Some(&view),
                    prism::cpg::ReturnFlowMode::On,
                );
                let reached = !additive || !above_cap;
                assert_eq!(
                    trace.in_frontier(result),
                    reached,
                    "round {round}, additive={additive}"
                );
                assert_eq!(
                    !trace.go_return_hops.is_empty(),
                    additive && reached,
                    "round {round}"
                );
            }
            assert_eq!(
                graph.return_flow_stats.return_flow_edges,
                if above_cap { 1 } else { 5 }
            );
            assert_eq!(graph.return_flow_stats, cold.return_flow_stats);
        }
    }
}

#[test]
fn go_forwarded_leaf_removed_and_restored() {
    let caller = "package p
type I interface { M(string) string; Put() }
type J interface { M(string) string }
func run(i I, in string) string {
  out := i.M(in)
  return out
}
";
    let carrier = "package p\ntype Wrap struct{ J }\nfunc (Wrap) Put() {}";
    let leaf = "package p\ntype Leaf struct{}\nfunc (Leaf) M(in string) string { return in }";
    let cache = TempDir::new().unwrap();
    let parse = |file: &str, source: &str| ParsedFile::parse(file, source, Language::Go).unwrap();
    let mut files = BTreeMap::from([
        ("caller.go".to_string(), parse("caller.go", caller)),
        ("wrap.go".to_string(), parse("wrap.go", carrier)),
    ]);
    for (round, present) in [true, false, true].into_iter().enumerate() {
        files.insert(
            "leaf.go".to_string(),
            parse("leaf.go", if present { leaf } else { "package p" }),
        );
        let hashes = compute_file_hashes(
            &files
                .iter()
                .map(|(file, parsed)| (file.clone(), parsed.source.clone()))
                .collect(),
        );
        let cold = CodePropertyGraph::build(&files);
        let partial = match load_cache(&hashes, false, cache.path()) {
            CacheResult::Miss if round == 0 => None,
            CacheResult::PartialHit {
                cached_call_graph,
                cached_dfg,
                changed_files,
            } if round > 0 => {
                assert_eq!(changed_files, BTreeSet::from(["leaf.go".to_owned()]));
                Some(CodePropertyGraph::build_incremental(
                    cached_call_graph,
                    cached_dfg,
                    &changed_files,
                    &files,
                    None,
                ))
            }
            _ => panic!("expected a cold miss followed by leaf-only partial hits"),
        };
        let saved = partial.as_ref().unwrap_or(&cold);
        save_cache(saved, &hashes, false, cache.path()).unwrap();
        let CacheResult::Hit(stored) = load_cache(&hashes, false, cache.path()) else {
            panic!("expected a stored hit");
        };
        let project = |graph: &CodePropertyGraph| {
            let site = graph
                .call_graph
                .calls
                .values()
                .flatten()
                .find(|site| site.caller.name == "run")
                .unwrap();
            let outcome = graph.call_graph.resolve_call_site_full(site);
            assert_eq!(
                outcome.resolved.len(),
                usize::from(present),
                "leaf target in round {round}"
            );
            assert!(outcome
                .resolved
                .iter()
                .all(|hit| hit.target.file == "leaf.go"
                    && hit.confidence == prism::resolution::ResolutionConfidence::Exact));
            assert_eq!(
                graph.return_flow_stats.return_flow_edges,
                usize::from(present)
            );
            let view = prism::reasoning::order::AstOrderView::new(graph, &files);
            let mut frontier = Vec::new();
            for seed in graph
                .nodes_at("caller.go", 5)
                .into_iter()
                .chain(graph.nodes_at("leaf.go", 3))
            {
                let trace = graph.taint_trace_nodes_with_mode(
                    &[seed],
                    Some(&view),
                    prism::cpg::ReturnFlowMode::On,
                );
                let Some(nodes) = trace.frontier_by_root.get(&seed) else {
                    continue;
                };
                let mut reached: Vec<_> = nodes
                    .iter()
                    .map(|&node| format!("{:?}", graph.node(node)))
                    .collect();
                reached.sort();
                frontier.push(reached);
            }
            frontier.sort();
            frontier
        };
        let expected = project(&cold);
        if let Some(partial) = &partial {
            assert_eq!(project(partial), expected);
        }
        assert_eq!(project(&stored), expected);
    }
}

#[test]
fn go_forwarded_returns_keep_the_old_frontier_and_certificates() {
    use std::fmt::Write;
    let caller = "package p
type I interface { M(string) string; Put() }
type J interface { M(string) string; LeafMark() }
func run(i I, in string) string {
    out := i.M(in)
    return out
}
func outer(i I, in string) string {
    final := run(i,in)
    return final
}";
    let parse = |file: &str, source: &str| ParsedFile::parse(file, source, Language::Go).unwrap();
    let mut mismatches = Vec::new();
    for old in [0, 1, 2] {
        for leaves in [1, 6] {
            let mut source = "package p\n".to_string();
            for n in 0..old {
                writeln!(source, "type A{n} struct{{}}\nfunc (A{n}) M(in string) string {{ return in }}\nfunc (A{n}) Put() {{}}").unwrap();
            }
            let mut forwarded =
                "package p\ntype Wrap struct{ J }\nfunc (Wrap) Put() {}\n".to_string();
            for n in 0..leaves {
                writeln!(forwarded, "type F{n} struct{{}}\nfunc (F{n}) M(in string) string {{ return in }}\nfunc (F{n}) LeafMark() {{}}").unwrap();
            }
            let mut files = BTreeMap::from([
                ("caller.go".to_string(), parse("caller.go", caller)),
                ("old.go".to_string(), parse("old.go", &source)),
            ]);
            if old == 1 {
                // Both methods are individually visible to the caller, but Decoy
                // never implements I in one build. The base still has a single target.
                files.insert(
                    "decoy_linux.go".to_string(),
                    parse(
                        "decoy_linux.go",
                        "package p
type Decoy struct{}
func (Decoy) M(in string) string { return in }",
                    ),
                );
                files.insert(
                    "decoy_windows.go".to_string(),
                    parse(
                        "decoy_windows.go",
                        "package p
func (Decoy) Put() {}",
                    ),
                );
            }
            let base = CodePropertyGraph::build(&files);
            files.insert(
                "forwarded.go".to_string(),
                parse("forwarded.go", &forwarded),
            );
            let head = CodePropertyGraph::build(&files);
            let want = base.return_flow_stats.return_flow_edges + usize::from(leaves == 1);
            let got = head.return_flow_stats.return_flow_edges;
            if got != want {
                mismatches.push(format!(
                    "{old} old and {leaves} forwarded: {got} return edges, expected {want}"
                ));
            }
            let skipped = head.return_flow_stats.return_flow_skipped_go_target_limit;
            let want_skipped = usize::from(old == 0 && leaves == 6);
            if skipped != want_skipped {
                mismatches.push(format!(
                    "{old} old and {leaves} forwarded: {skipped} cap skips, expected {want_skipped}"
                ));
            }
            if old > 0 {
                assert_eq!(
                    head.return_flow_stats.return_flow_suppression_certified,
                    base.return_flow_stats.return_flow_suppression_certified,
                    "certificates with {old} old and {leaves} forwarded"
                );
            }
            let frontier = |g: &CodePropertyGraph, file: &str, line| {
                let view = prism::reasoning::order::AstOrderView::new(g, &files);
                g.nodes_at(file, line)
                    .into_iter()
                    .filter(|&node| matches!(g.node(node), prism::cpg::CpgNode::Variable { .. }))
                    .map(|seed| {
                        let trace = g.taint_trace_nodes_with_mode(
                            &[seed],
                            Some(&view),
                            prism::cpg::ReturnFlowMode::On,
                        );
                        let reached = trace.frontier_by_root[&seed]
                            .iter()
                            .map(|&node| format!("{:?}", g.node(node)))
                            .collect::<BTreeSet<_>>();
                        (format!("{:?}", g.node(seed)), reached)
                    })
                    .collect::<BTreeMap<_, _>>()
            };
            for (file, line) in [
                ("caller.go", 5),
                ("caller.go", 9),
                ("old.go", 3),
                ("old.go", 6),
            ] {
                let before = frontier(&base, file, line);
                let after = frontier(&head, file, line);
                for (seed, before) in before {
                    let after = &after[&seed];
                    assert!(
                        before.is_subset(after),
                        "lost frontier with {old} old and {leaves} forwarded from {seed}: {:?}",
                        before.difference(after).collect::<Vec<_>>()
                    );
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn go_only_forwarded_return_is_walked_at_its_call() {
    let caller = "package p
type I interface { M(string) string; Put() }
type J interface { M(string) string }
type Wrap struct{ J }
func (Wrap) Put() {}
func Call(x I, s string) string {
    result := x.M(s)
    return result
}
func Other(l Leaf, s string) string {
    unrelated := l.M(s)
    return unrelated
}
";
    let leaf = "package p
type Leaf struct{}
func (Leaf) M(s string) string {
    return s
}
";
    let mut misses = Vec::new();
    for (asserted, extra) in [(false, false), (false, true), (true, false), (true, true)] {
        let caller = if asserted {
            caller
                .replace("x I", "x any")
                .replace("x.M(s)", "x.(I).M(s)")
        } else {
            caller.to_owned()
        };
        let parse = |file, source| ParsedFile::parse(file, source, Language::Go).unwrap();
        let mut files = BTreeMap::from([
            ("caller.go".into(), parse("caller.go", &caller)),
            ("leaf.go".into(), parse("leaf.go", leaf)),
        ]);
        if extra {
            files.insert(
                "extra.go".into(),
                parse(
                    "extra.go",
                    "package p\ntype Extra struct{}\nfunc (Extra) M(s string) string { return s }",
                ),
            );
        }
        let graph = CodePropertyGraph::build(&files);
        assert_eq!(
            graph.return_flow_stats.return_flow_edges,
            2 + usize::from(extra)
        );
        let seed = graph.nodes_at("leaf.go", 4).into_iter().find(|&node| {
            matches!(graph.node(node), prism::cpg::CpgNode::Variable { access: prism::cpg::VarAccess::Use, path, .. } if path.base == "s")
        }).unwrap();
        let view = prism::reasoning::order::AstOrderView::new(&graph, &files);
        let walked =
            graph.taint_trace_nodes_with_mode(&[seed], Some(&view), prism::cpg::ReturnFlowMode::On);
        let result = graph
            .nodes_at("caller.go", 8)
            .into_iter()
            .any(|node| walked.frontier_by_root[&seed].contains(&node));
        if !result || walked.go_return_hops.len() != 1 {
            misses.push(format!(
                "asserted={asserted}, extra={extra}: reached={result}, added hops={}",
                walked.go_return_hops.len()
            ));
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}
