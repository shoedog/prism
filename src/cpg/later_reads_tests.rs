use super::{CodePropertyGraph, CpgEdge, CpgNode, ReturnFlowMode, VarAccess};
use crate::ast::ParsedFile;
use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use petgraph::visit::EdgeRef;
use std::collections::BTreeMap;

#[test]
fn later_reads_are_counted_in_dfg_stats() {
    let path = "app.py";
    let source = "def h(a): pass\ndef g(b):\n    print(b)\ndef run():\n    x = 7\n    h(x); g(x)\n";
    let parsed = ParsedFile::parse(path, source, Language::Python).unwrap();
    let cpg = CodePropertyGraph::build(&BTreeMap::from([(path.into(), parsed)]));
    let dump = crate::navigation::queries::dfg_edge_dump(&cpg);
    assert_eq!(cpg.dfg_label_stats.dfg_label_exact, dump.len(), "{dump:?}");
}

#[test]
fn later_reads_copy_every_label_and_count_carried_edges() {
    use super::{FlowConfidence, FlowDoubt};
    use crate::data_flow::{test_support::with_labeled_edges, FlowEdge, VarAccessKind};

    let path = "app.py";
    let source = "def h(a): pass\ndef g(b): print(b)\ndef run():\n    x = 1\n    x = 2\n    x = 3\n    x = 4\n    x = 5\n    x = 6\n    while True:\n        h(x); g(x)\n        x = 7\n";
    let files = BTreeMap::from([(
        path.into(),
        ParsedFile::parse(path, source, Language::Python).unwrap(),
    )]);
    let ordinary = CodePropertyGraph::build(&files);
    let first = ordinary
        .dfg
        .all_locations_at(path, 11)
        .into_iter()
        .find(|loc| loc.kind == VarAccessKind::Use && loc.path.base == "x")
        .unwrap();
    let mut defs = ordinary.dfg.all_defs_of(path, "x");
    defs.sort_by_key(|loc| loc.line);
    let labels = [
        FlowDoubt::Killed { kill_line: 5 },
        FlowDoubt::SameLine,
        FlowDoubt::CfgIncomplete,
        FlowDoubt::AliasUnstable,
        FlowDoubt::CallNameOnly,
        FlowDoubt::BuiltinCallback,
    ]
    .map(FlowConfidence::NameOnly);
    let flows = defs
        .into_iter()
        .zip(labels.into_iter().chain([FlowConfidence::Exact]))
        .map(|(from, label)| {
            (
                FlowEdge {
                    from,
                    to: first.clone(),
                },
                label,
            )
        });
    let dfg = with_labeled_edges(&ordinary.dfg, flows);
    let cpg = CodePropertyGraph::assemble_graph_in(ordinary.call_graph, dfg, &files, None, None);
    let dump = crate::navigation::queries::dfg_edge_dump(&cpg);
    let stats = cpg.dfg_label_stats;
    for (label, count) in [
        (None, stats.dfg_label_exact),
        (Some("killed"), stats.dfg_label_nameonly_killed),
        (Some("sameline"), stats.dfg_label_nameonly_sameline),
        (
            Some("cfg_incomplete"),
            stats.dfg_label_nameonly_cfg_incomplete,
        ),
        (
            Some("alias_unstable"),
            stats.dfg_label_nameonly_alias_unstable,
        ),
        (Some("call_nameonly"), stats.dfg_label_nameonly_call),
        (
            Some("builtin_callback"),
            stats.dfg_label_nameonly_builtin_callback,
        ),
    ] {
        assert!(count >= 2, "{label:?} must appear on both reads");
        assert_eq!(
            count,
            dump.iter().filter(|edge| edge.doubt == label).count(),
            "{label:?}"
        );
    }
    let carried = dump
        .iter()
        .filter(|edge| {
            edge.doubt.is_none()
                && edge.from.access == "def"
                && edge.from.line == 12
                && edge.to.line == 11
        })
        .count();
    assert_eq!(carried, 2);
    assert_eq!(stats.dfg_label_loop_carried, carried);
}

#[test]
fn later_reads_are_visible_in_the_crossing_and_hidden_from_both_frontier_counts() {
    use crate::api::{nav_session, NavOptions};
    use crate::reasoning::{seeds::SeedSpec, taint_reaches::taint_reaches, types::Reachability};
    let dir = tempfile::tempdir().unwrap();
    let source = "def h(a): pass\ndef g(b):\n    print(b)\ndef run():\n    x = 7\n    h(x); g(x)\n";
    std::fs::write(dir.path().join("main.py"), source).unwrap();
    let mut options = NavOptions::default();
    options.no_cache = true;
    let session = nav_session(dir.path(), &options).unwrap();
    let at = |line| SeedSpec::Loc {
        file: "main.py".into(),
        line,
    };
    let frontier = taint_reaches(&session, &[at(5)], None).unwrap();
    let witness = taint_reaches(&session, &[at(5)], Some(&[at(3)])).unwrap();
    let summary = witness.reasoning.unwrap();
    assert_eq!(summary.reachability, Some(Reachability::Reached));
    assert!(witness
        .graph
        .unwrap()
        .nodes
        .iter()
        .any(|node| { node.location.start_byte == source.rfind('x').unwrap() }));
    assert_eq!(summary.frontier_count, frontier.items.len());
}

fn assert_later_read_cases(
    language: Language,
    path: &str,
    cases: &[(&str, bool)],
    wrap: impl Fn(&str) -> String,
) {
    let mut mismatches = Vec::new();
    for &(body, expected) in cases {
        let source = wrap(body);
        let parsed = ParsedFile::parse(path, &source, language).unwrap();
        assert!(!parsed.tree.root_node().has_error(), "{source}");
        let cpg = CodePropertyGraph::build(&BTreeMap::from([(path.into(), parsed)]));
        let marker = "/* actual */";
        let at = source
            .find(marker)
            .map_or_else(|| source.rfind('x').unwrap(), |at| at + marker.len());
        let found = cpg.node_indices().any(|node| {
            cpg.is_later_argument_read(node)
                && matches!(cpg.node(node), CpgNode::Variable { start_byte, .. } if *start_byte == at)
        });
        if expected != found {
            mismatches.push((body, expected, found));
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

#[test]
fn later_reads_keep_only_the_argument_definitions() {
    let mut mismatches = Vec::new();
    for (language, path, program, stale, fresh) in [
        (
            Language::Go,
            "app.go",
            "package p\ntype T struct{ id string }\nfunc show(a string, b T) {\n println(a)\n _ = b\n}\nfunc f(c, d []T) {\n for _, x := range c {\n  println(x.id)\n }\n for _, x := range d {\n  show(x.id, |x)\n }\n}\n",
            Some(8),
            &[11][..],
        ),
        (
            Language::Python,
            "app.py",
            "def fmt(v): print(v)\ndef render(rows, v): print(v)\ndef f(rows):\n    x = input()\n    x = 'safe'\n    render([fmt(x) for _ in rows], |x)\n",
            Some(4),
            &[5],
        ),
        (
            Language::Go,
            "app.go",
            "package main\ntype T struct{ id string }\nfunc show(a string, b T) {\n println(a)\n println(b.id)\n _ = b\n}\nfunc f(x T) {\n show(x.id, |x)\n x = T{\"later\"}\n}\nfunc main() { f(T{\"safe\"}) }\n",
            Some(10),
            &[8],
        ),
        (
            Language::Python,
            "app.py",
            "def show(a, b): print(b)\ndef f(x):\n    show([x for _ in (1,)], |x)\n    x = 'later'\nf('safe')\n",
            Some(4),
            &[2],
        ),
        (
            Language::Go,
            "app.go",
            "package main\ntype T struct{ id string }\nfunc show(a string, b T) {\n println(a)\n println(b.id)\n _ = b\n}\nfunc f(x T) {\n for i := 0; i < 2; i++ {\n  show(x.id, |x)\n  x = T{\"later\"}\n }\n}\nfunc main() { f(T{\"safe\"}) }\n",
            None,
            &[8, 11],
        ),
        (
            Language::Python,
            "app.py",
            "def show(a, b): print(b)\ndef f(x):\n    for _ in range(2):\n        show([x for _ in (1,)], |x)\n        x = 'later'\nf('safe')\n",
            None,
            &[2, 5],
        ),
    ] {
        let incoming = |split: bool| {
            let separator = if split { "\n        " } else { "" };
            let at = program.find('|').unwrap() + separator.len();
            let source = program.replace('|', separator);
            let parsed = ParsedFile::parse(path, &source, language).unwrap();
            assert!(!parsed.tree.root_node().has_error(), "{source}");
            let actual_line = parsed.line_for_byte(at);
            let cpg = CodePropertyGraph::build(&BTreeMap::from([(path.into(), parsed)]));
            let actual = cpg.node_indices().find(|&node| {
                matches!(cpg.node(node), CpgNode::Variable { start_byte, path, line, access: VarAccess::Use, .. }
                    if path.is_simple() && path.base == "x" && if split { *line == actual_line } else { *start_byte == at })
            }).unwrap_or_else(|| panic!("{source}\n{:?}", crate::navigation::queries::dfg_edge_dump(&cpg)));
            assert_eq!(cpg.is_later_argument_read(actual), !split);
            cpg.graph
                .edges_directed(actual, petgraph::Direction::Incoming)
                .filter_map(|edge| match (cpg.node(edge.source()), edge.weight()) {
                    (CpgNode::Variable { line, access: VarAccess::Def, .. }, CpgEdge::DataFlow(_)) =>
                        Some(line - usize::from(split && *line > actual_line)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let split = incoming(true);
        let inline = incoming(false);
        let expected = |lines: &[usize]| {
            stale.is_none_or(|stale| !lines.contains(&stale))
                && fresh.iter().all(|line| lines.contains(line))
        };
        assert!(expected(&split), "{program}: {split:?}");
        if !expected(&inline) {
            mismatches.push((program, inline));
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:?}");
}

#[test]
fn later_reads_go_require_shared_definitions() {
    assert_later_read_cases(
        Language::Go,
        "app.go",
        &[
            ("h(x); g(x)", true),
            ("g2(h(x), x)", true),
            ("if h(x) > 0 { g(x) }", true),
            ("if coin() { h(x) } else { g(x) }", true),
            ("switch coin() { case true: h(x); case false: g(x) }", true),
            ("for i := h(x); i > 0; i = g2(i, x) { }", true),
            ("for i := h(x); i > 0; i = g2(i, x) {\n x = 3\n }", false),
            ("defer h(x); g(x)", true),
            ("defer func() { h(x) }(); g(x)", false),
            (
                "save := func() { x = 3 }; _ = save\n h(x); save(); g(x)",
                false,
            ),
            ("p := &x\n h(x); *p = 3; g(x)", false),
            (
                "{\n x := new(Box)\n x.field = 7\n p := &(*x).field\n show(x); *p = 3; show(x)\n }",
                false,
            ),
            (
                "{\n x := new(Box)\n x.field = 7\n p := new(int)\n show(x); *p = 3; show(x)\n }",
                true,
            ),
            ("{\n x := Number(x)\n pair(x.change(), x)\n }", false),
            ("{\n x := Number(x)\n pair(x.steady(), x)\n }", true),
            ("{\n var x Stable\n observe(x.change(), x)\n }", true),
            ("{\n x := &Box{}\n step(x.change(), x)\n }", false),
            (
                "{\n x := &Box{}\n for i := head(x); i > 0; i = step(i, /* actual */x) { x.get() }\n }",
                true,
            ),
            (
                "save := func() { for x = range []int{3} {} }\n h(x); save(); g(x)",
                false,
            ),
            ("if coin() { goto L }; h(x); L: g(x)", false),
            ("h(x); x = 3; g(x)", false),
            ("h(x); _ = &x; g(x)", false),
            ("h(x); if x := 3; x > 0 { g(x) }", false),
            ("h(x); func() { g(x) }()", false),
            ("func() { h(x); g(x) }()", true),
            (
                "if true { goto done }; x = 7\n h(x); return; done: g(x)",
                false,
            ),
            ("if false { x = 7\n h(x) } else { g(x) }", false),
            ("switch 1 { case 0: x = 7\n h(x); case 1: g(x) }", false),
            ("h(x); return; g(x)", false),
            ("{ h(x); return }; g(x)", false),
            ("{ h(x); return; println(0) }; g(x)", false),
            ("{ { h(x); return } }; g(x)", false),
            ("L: { h(x); return }; g(x)\n goto L", false),
            ("{\n h(x); return }; g(x)", false),
            ("for coin() { { h(x); continue }; g(x) }", false),
            ("L: for coin() { for coin() { { h(x); continue L }; g(x) } }", false),
            ("L: for coin() { for coin() { { h(x); break L }; g(x) } }", false),
            ("{ h(x); goto done }; g(x)\n done: return", false),
            ("if coin() { h(x); return } else { return }; g(x)", false),
            ("if true { h(x); return }; g(x)", true),
            ("for { h(x); return }; g(x)", false),
            ("switch { default: h(x); return }; g(x)", false),
            ("switch any(0).(type) { case int: h(x); return; default: return }; g(x)", false),
            ("switch 1 { case 1: h(x); fallthrough; default: return }; g(x)", false),
            ("select { default: h(x); return }; g(x)", false),
            ("switch 2 { case 1: h(x); break; case 2: g(x) }", true),
            ("switch 1 { case 1: h(x); fallthrough; case 2: g(x) }", true),
            ("switch 2 { case 1: h(x); return; case 2: g(x) }", true),
            ("switch 2 { case h(x)+1: return; case g2(0, x)+3: }", true),
            ("switch any(0).(type) { case string: h(x); return; case int: g(x) }", true),
            ("ch := make(chan int, 1); ch <- 1\n select { case <-make(chan int): h(x); return; case <-ch: g(x) }", true),
            ("ch := make(chan int, 1)\n select { case make(chan int) <- h(x): return; case ch <- g2(0, x): }", true),
            ("h(x); select {}; g(x)", false),
            ("ch := make(chan int, 1); ch <- 1\n h(x); select { case <-ch: return }; g(x)", false),
            ("ch := make(chan int, 1); ch <- 1\n h(x); select { case <-ch: break }; g(x)", true),
            ("ch := make(chan int, 1); ch <- 1\n h(x); select { case <-ch: println(1) }; g(x)", true),
            ("ch := make(chan int, 1); ch <- 1\n h(x); select { case <-ch: select { default: break }; return }; g(x)", false),
            ("h(x); panic(1); g(x)", false),
            ("h(x); (panic)(1); g(x)", false),
            ("h(x); (panic(1)); g(x)", false),
            ("panic := func(int) {}\n h(x); panic(1); g(x)", true),
            ("defer func() { recover() }()\n h(x); defer panic(1); g(x)", true),
            ("h(x); if coin() { return }; g(x)", true),
            ("h(x); switch { case coin(): return }; g(x)", true),
            ("h(x); for coin() { break }; g(x)", true),
            ("h(x); for { break }; g(x)", true),
            ("h(x); switch { default: break }; g(x)", true),
            ("_ = func() func(int) { return func(x int) {\n g2(h(x), x)\n } }", true),
            // Here the legacy Use is anchored at the literal's signature.
            ("_ = func(x int) { g2(h(x), x) }", false),
            ("_ = func(x int) {\n g2(h(x), x)\n }", true),
            ("invoke(func(x int) {\n g2(h(x), x)\n })", true),
            ("_ = func() (x int) {\n g2(h(x), x); return\n }", true),
            ("func(x int) {\n g2(h(x), /* actual */x)\n }(x)", true),
            ("go func(x int) {\n g2(h(x), /* actual */x)\n }(x)", true),
            ("defer func(x int) {\n g2(h(x), /* actual */x)\n }(x)", true),
            ("g2(h(x), /* actual */x); _ = func(x int) { g(x) }", true),
            ("ch := make(chan int); select { case x = <-ch:\n g2(h(x), x)\n }", true),
            ("ch := make(chan int); select { case x = <-ch: g2(h(x), x) }", true),
            ("ch := make(chan int); h(x); select { case x = <-ch: g(x) }", false),
        ],
        |body| {
            format!(
                concat!(
                    "package main\ntype Number int\n",
                    "type Box struct {{ field int }}\n",
                    "type Stable int\n",
                    "func show(p *Box) {{ value := p; println(value.field) }}\n",
                    "func (b *Box) get() int {{ return b.field }}\n",
                    "func (b *Box) change() int {{ b.field = 3; return 0 }}\n",
                    "func head(b *Box) int {{ return b.get() }}\n",
                    "func step(i int, b *Box) int {{ println(b); return i-1 }}\n",
                    "func (n *Number) change() int {{ *n = 3; return 0 }}\n",
                    "func (n Number) steady() int {{ return int(n) }}\n",
                    "func pair(a int, b Number) {{ println(b) }}\n",
                    "func (s Stable) change() int {{ return int(s) }}\n",
                    "func observe(a int, b Stable) {{ println(b) }}\n",
                    "func coin() bool {{ return true }}\n",
                    "func h(a int) int {{ return a }}\n",
                    "func g(b int) {{ println(b) }}\n",
                    "func g2(a,b int) int {{ println(b); return a-1 }}\n",
                    "func invoke(f func(int)) {{ f(7) }}\n",
                    "func main() {{\n x := 2\n {}\n}}\n",
                ),
                body
            )
        },
    );
}

#[test]
fn go_panic_shadowed_in_another_file_can_return() {
    let source = "package main\nfunc h(a int) int { return a }\nfunc g(b int) { println(b) }\nfunc main() {\n x := 2\n h(x); panic(1); g(x)\n}\n";
    for (other, expected) in [
        ("package main\nvar panic = func(int) {}\n", true),
        ("package other\nvar panic = func(int) {}\n", false),
    ] {
        let files = BTreeMap::from([
            (
                "app.go".into(),
                ParsedFile::parse("app.go", source, Language::Go).unwrap(),
            ),
            (
                "other.go".into(),
                ParsedFile::parse("other.go", other, Language::Go).unwrap(),
            ),
        ]);
        let cpg = CodePropertyGraph::build(&files);
        assert_eq!(
            cpg.node_indices()
                .any(|node| cpg.is_later_argument_read(node)),
            expected,
            "{other}"
        );
    }
}

#[test]
fn later_reads_python_require_shared_definitions() {
    assert_later_read_cases(
        Language::Python,
        "app.py",
        &[
            ("h(x); g(x)", true),
            ("g2(h(x), x)", true),
            ("h(x); x = 3; g(x)", false),
            ("h(x); x.a = 3; g(x)", false),
            ("x = Box()\n    h(x); setattr(x, 'a', 3); g(x)", false),
            ("x = Box()\n    h(x); delattr(x, 'a'); g(x)", false),
            (
                "x = Box()\n    setattr(\n        # store\n        x, 'a', 3); g(x)",
                false,
            ),
            ("(x := (\n        h(x))); g(x)", false),
            ("h(x); [g(x) for x in (3,)]", false),
            ("if False: h(x)\n    else: g(x)", false),
            ("if True: h(x); g(x)", true),
            ("if h(x): g(x)", true),
            ("h(x) and g(x)", true),
            ("True and h(x) and g(x)", true),
            ("False and h(x) or g(x)", true),
            ("x and g(x)", false), // The ordinary graph already contains the actual.
            ("False and h(x); g(x)", true),
            ("h(x) if False else g(x)", true),
            ("0 if h(x) else g(x)", true),
            ("h(x) < g(x)", true),
            ("0 > 1 < h(x); g(x)", true),
            ("y[h(x)] = g(x)", true),
            ("use(k=h(x), *g(x))", true),
            ("(lambda: h(x)); g(x)", false),
            ("[h(x) for _ in ()]; g(x)", true),
            ("gen = (h(x) for _ in (1,)); g(x)", false),
            ("try: raise ValueError\n    except: h(x); g(x)", true),
            (
                "def change():\n        nonlocal x\n        x = 3\n    h(x); change(); g(x)",
                false,
            ),
            ("h(x); [g(x) for _ in (1,)]", true),
            ("h(x); [v for v in g(x)]", true),
            ("[v for v in values(x)]; g(x)", true),
            ("[h(x) for v in values(x)]", true),
            ("return h(x); g(x)", false),
        ],
        |body| {
            format!(
                concat!(
                    "class Box:\n    def __init__(self): self.a = 2\n",
                    "def h(a): return a\n",
                    "def g(b): print(b)\n",
                    "def g2(a,b): print(b)\n",
                    "def use(*args, **kwargs): pass\n",
                    "def values(a): return (a,)\n",
                    "def run():\n    x = 2\n    y = {{}}\n    {}\nrun()\n",
                ),
                body
            )
        },
    );
}

#[test]
fn later_argument_call_identity_and_line_projection_survive_cache() {
    let path = "app.py";
    let source = "def g(q, p):\n    print(p)\ndef run():\n    x = 7\n    g(x, 0); g(0, x)\n";
    let mut sources = BTreeMap::from([
        (path.into(), source.into()),
        ("extra.py".into(), "n = 1\n".into()),
    ]);
    let parse = |sources: &BTreeMap<String, String>| {
        sources
            .iter()
            .map(|(name, text)| {
                (
                    name.clone(),
                    ParsedFile::parse(name, text, Language::Python).unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    let inspect = |cpg: &CodePropertyGraph, files: &BTreeMap<_, _>| {
        let later: Vec<_> = cpg
            .node_indices()
            .filter(|&node| cpg.is_later_argument_read(node))
            .collect();
        let &[actual] = later.as_slice() else {
            panic!("expected a single later argument")
        };
        assert!(!cpg.nodes_at(path, 5).contains(&actual));
        let location = cpg.to_var_location(actual).unwrap();
        assert_ne!(cpg.var_node_for_location(&location), Some(actual));
        let edge = cpg
            .graph
            .edges(actual)
            .find(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
            .unwrap();
        let formal = edge.target();
        assert!(
            matches!(cpg.node(formal), CpgNode::Variable { access: VarAccess::Def, path, .. } if path.base == "p")
        );
        let view = AstOrderView::new(cpg, files);
        let site = cpg
            .ledger_site(actual, formal, super::Relation::CallDescent, Some(&view))
            .unwrap();
        assert_eq!(site.location.start_byte, source.find("g(0, x)").unwrap());
        assert_eq!(site.location.slot, Some(1));
        let seed = cpg.all_defs_of(path, "x").into_iter().next().unwrap();
        let root = cpg.var_node_for_location(&seed).unwrap();
        let trace = cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
        assert!(trace.frontier().contains(&formal));
        let formal_loc = cpg.to_var_location(formal).unwrap();
        let (upstream, seeds) = cpg.dfg_backward_reachable_bounded(&formal_loc);
        assert!(upstream.contains(&location));
        assert!(seeds.contains(&seed));
        assert!(!seeds.contains(&location));
        cpg.edge_dump()
    };
    let dir = tempfile::tempdir().unwrap();
    let files = parse(&sources);
    let cold = CodePropertyGraph::build(&files);
    let expected = inspect(&cold, &files);
    let hashes = compute_file_hashes(&sources);
    save_cache(&cold, &hashes, false, dir.path()).unwrap();
    let CacheResult::Hit(warm) = load_cache(&hashes, false, dir.path()) else {
        panic!("expected full hit")
    };
    assert_eq!(inspect(&warm, &files), expected);

    sources.insert("extra.py".into(), "n = 22\n".into());
    let files = parse(&sources);
    let hashes = compute_file_hashes(&sources);
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&hashes, false, dir.path())
    else {
        panic!("expected partial hit")
    };
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &files,
        None,
    );
    assert_eq!(
        inspect(&partial, &files),
        inspect(&CodePropertyGraph::build(&files), &files)
    );
}

#[test]
fn go_formal_on_an_earlier_row_feeds_both_arguments() {
    let path = "app.go";
    for call in ["g(x, x)", "g(x,\n        x)"] {
        let source = format!(
            "package p\nfunc g(q, p int) {{\n    println(q, p)\n}}\nfunc run(x int) {{\n    {call}\n}}\n"
        );
        let parsed = ParsedFile::parse(path, &source, Language::Go).unwrap();
        let files = BTreeMap::from([(path.into(), parsed)]);
        let cpg = CodePropertyGraph::build(&files);
        let source = cpg.all_defs_of(path, "x").into_iter().next().unwrap();
        let root = cpg.var_node_for_location(&source).unwrap();
        let view = AstOrderView::new(&cpg, &files);
        let trace = cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
        for name in ["q", "p"] {
            let formal = cpg.all_defs_of(path, name).into_iter().next().unwrap();
            assert!(
                trace
                    .frontier()
                    .contains(&cpg.var_node_for_location(&formal).unwrap()),
                "{call}: {name}"
            );
        }
    }
}

#[test]
fn constructor_binding_keeps_the_physical_keyword_slot_and_file() {
    let path = "app.py";
    let source = "class Box:\n    def __init__(self, q, p):\n        self.value = q\ndef run(x):\n    Box(p=x, q=x)\n";
    let parsed = ParsedFile::parse(path, source, Language::Python).unwrap();
    let files = BTreeMap::from([(path.into(), parsed)]);
    let cpg = CodePropertyGraph::build(&files);
    let later = cpg
        .node_indices()
        .find(|&node| cpg.is_later_argument_read(node))
        .unwrap();
    let (_, site) = cpg
        .call_graph
        .python_constructors
        .incoming()
        .next()
        .unwrap();
    let formal = cpg
        .graph
        .edges(later)
        .find(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
        .unwrap()
        .target();
    let view = AstOrderView::new(&cpg, &files);
    let crossing = cpg
        .ledger_site(later, formal, super::Relation::CallDescent, Some(&view))
        .unwrap();
    assert_eq!(crossing.location.slot, Some(1));
    let mut actual = cpg.to_var_location(later).unwrap();
    assert!(cpg.python_constructor_argument_bound(site, &actual));
    actual.file = "other.py".into();
    assert!(!cpg.python_constructor_argument_bound(site, &actual));
}
