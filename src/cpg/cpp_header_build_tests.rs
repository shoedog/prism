//! A `.h` file that is read as C++ (#529) in the graph. Its text decides, so an edit can turn it.

use super::cpp_member_call_tests::{change, facts};
use super::{CpgEdge, CpgNode, FlowConfidence, VarAccess};
use crate::api::{nav_session, NavOptions};
use crate::languages::Language;
use crate::reasoning::{seeds::SeedSpec, taint_reaches::taint_reaches, types::Reachability};
use crate::resolution::js_ts::routes::alias_tests::checkout;

const C: &str = "int f(int a);\nint g(int a);\n";
const CPP: &str = "namespace n {\nint f(int a);\nint g(int a);\n}\nclass Q {\n public:\n  void cleanup() {}\n  int get() { return 1; }\n};\ninline int f(double a) { return 1; }\n";
const PLAIN: &str = "inline int f(double a) { return 1; }\nint get(void) { return 1; }\n";
const CALLER: &str = "#include \"x.h\"\nint g(int a) { return a; }\nint h() { Q q; return f(1) + g(1) + q.get(); }\n";

/// The header goes from C to C++ and back; the callers do not change.
#[test]
fn a_header_that_turns_matches_cold() {
    for (one, two) in [(C, CPP), (PLAIN, CPP), ("", CPP), (C, PLAIN)] {
        let read = |text: &str| Language::detect("x.h", text).unwrap();
        assert_eq!(read(two) == Language::Cpp, two == CPP);
        assert_eq!(read(one), Language::C);
        let files = |text| {
            [
                ("a.cc", CALLER),
                ("x.h", text),
                ("c.c", "void drop(struct T *t) { t->cleanup(); }\n"),
                ("p.py", "def ask(x): return x.get()\n"),
                ("p2.py", "class A:\n    def get(self): return 1\n"),
            ]
        };
        let (before, after) = change(&files(one), "x.h", two);
        assert_eq!(change(&files(two), "x.h", one), (after, before));
    }
}

/// The loader reads a directory with its cache; a header goes away and comes back.
#[test]
fn a_header_that_comes_and_goes_matches_cold() {
    let (_dir, root) = checkout(&[("a.cc", CALLER), ("x.h", CPP)]);
    let cache = tempfile::tempdir().unwrap();
    let read = |cache_dir: Option<&std::path::Path>| {
        let options = NavOptions {
            no_cache: cache_dir.is_none(),
            cache_dir: cache_dir.map(Into::into),
            ..Default::default()
        };
        facts(&nav_session(&root, &options).unwrap().index.cpg)
    };
    let mut all = Vec::new();
    for there in [true, false, true] {
        if there {
            std::fs::write(root.join("x.h"), CPP).unwrap();
        } else {
            std::fs::remove_file(root.join("x.h")).unwrap();
        }
        let cold = read(None);
        assert_eq!(read(Some(cache.path())), cold, "{there}");
        assert_eq!(read(Some(cache.path())), cold, "{there}: stored");
        all.push(cold);
    }
    assert!(all[0] == all[2] && all[0] != all[1]);
}

#[test]
fn nested_classes_match_cold_after_a_change() {
    let class = |name: &str| {
        format!("template <class T> class {name} {{\n class It {{\n  bool end() {{ return true; }}\n  bool go() {{ return end(); }}\n }};\n}};\n")
    };
    let (one, two) = (class("A"), class("B"));
    let files = [("a.cc", one.as_str()), ("x.h", C)];
    let (before, after) = change(&files, "x.h", &two);
    assert_eq!((before.len(), after.len()), (1, 0), "{before:?} {after:?}");
    let files = [("a.cc", one.as_str()), ("x.h", two.as_str())];
    assert_eq!(change(&files, "x.h", C), (after, before));
}

/// A value goes into a function that only C++ can read, by way of the loader and its cache.
#[test]
fn a_function_in_a_header_is_reached() {
    let header = "inline void sink(int v) {}\nnamespace n {\ntemplate <class T> struct Z { };\n  inline auto put(int v) -> int {\n    int w = v;\n    return w;\n  }\n}\n";
    let source = "#include \"x.h\"\nvoid h() {\n  int input = 1;\n  int y = input;\n  put(y);\n}\n";
    let (dir, root) = checkout(&[("a.cc", source), ("x.h", header)]);
    let cache = tempfile::tempdir().unwrap();
    let options = NavOptions {
        cache_dir: Some(cache.path().into()),
        ..Default::default()
    };
    let at = |file: &str, line| SeedSpec::Loc {
        file: file.into(),
        line,
    };
    let mut all = Vec::new();
    for _ in 0..2 {
        let session = nav_session(&root, &options).unwrap();
        let found = taint_reaches(&session, &[at("a.cc", 4)], Some(&[at("x.h", 5)])).unwrap();
        assert_eq!(
            found.reasoning.unwrap().reachability,
            Some(Reachability::Reached)
        );
        all.push(facts(&session.index.cpg));
    }
    assert_eq!(all[0], all[1]);
    drop(dir);
}

#[test]
fn cpp_header_c_linkage_keeps_the_argument_edge_and_taint() {
    let caller = "int api(int);\nint invoke(int data) { return api(data); }\n";
    let implementation = "struct S {\n static int value(int x) { return x + 1; }\n};\nextern \"C\" {\nint api(int x) { return S::value(x); }\n}\n";
    let prior = "namespace n {\nextern \"C\" int api(int);\nstruct S { static int value(int x) { return x + 1; } };\n\nint api(int x) { return S::value(x); }\n}\n";
    let template = "struct S {\n static int value(int x) { return x + 1; }\n};\ntemplate <class T>\nint api(T x) { return S::value(x); }\n";
    let mut results = Vec::new();
    for header in [implementation, prior, template] {
        let (_dir, root) = checkout(&[("use.c", caller), ("impl.h", header)]);
        let session = nav_session(
            &root,
            &NavOptions {
                no_cache: true,
                ..Default::default()
            },
        )
        .unwrap();
        let cpg = &session.index.cpg;
        let edge = cpg.graph.edge_indices().any(|edge| {
            let CpgEdge::DataFlow(label) = cpg.graph[edge] else { return false };
            let (from, to) = cpg.graph.edge_endpoints(edge).unwrap();
            let (from, to) = (cpg.node(from), cpg.node(to));
            matches!(from, CpgNode::Variable { path, access: VarAccess::Use, .. } if path.base == "data")
                && matches!(to, CpgNode::Variable { path, access: VarAccess::Def, .. } if path.base == "x")
                && (from.file(), from.line(), to.file(), to.line()) == ("use.c", 2, "impl.h", 5)
                && label == FlowConfidence::Exact
        });
        let at = |file: &str, line| SeedSpec::Loc {
            file: file.into(),
            line,
        };
        let found = taint_reaches(&session, &[at("use.c", 2)], Some(&[at("impl.h", 5)])).unwrap();
        results.push((edge, found.reasoning.unwrap().reachability));
    }
    assert_eq!(
        results,
        [
            (true, Some(Reachability::Reached)),
            (true, Some(Reachability::Reached)),
            (false, Some(Reachability::NotReached))
        ]
    );
}

#[test]
fn cpp_header_cpp_only_rivals_leave_exact_c_flow() {
    let caller = (
        "use.c",
        "int api(int);\nint invoke(int data) { return api(data); }\n",
    );
    let real = (
        "real.c",
        "int api(int x) {\n int y = x + 1;\n return y;\n}\n",
    );
    let at = |file: &str, line| SeedSpec::Loc {
        file: file.into(),
        line,
    };
    let mut failures = Vec::new();
    for (scope, prefix, suffix) in [
        ("namespace", "namespace n {\n", "}\n"),
        ("file", "class Tag {};\n", ""),
    ] {
        for (row, definition) in [
            ("trailing", "auto api(int x) -> int { return x; }"),
            ("decltype", "decltype(0) api(int x) { return x; }"),
            ("default", "int api(int x = 0) { return x; }"),
            ("control", "int other(int x) { return x; }"),
        ] {
            let header = format!("{prefix}{definition}\n{suffix}");
            let (_dir, root) = checkout(&[caller, real, ("impl.h", &header)]);
            let session = nav_session(
                &root,
                &NavOptions {
                    no_cache: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let cpg = &session.index.cpg;
            let exact = cpg.graph.edge_indices().any(|edge| {
                let CpgEdge::DataFlow(FlowConfidence::Exact) = cpg.graph[edge] else {
                    return false;
                };
                let (from, to) = cpg.graph.edge_endpoints(edge).unwrap();
                let (from, to) = (cpg.node(from), cpg.node(to));
                matches!(from, CpgNode::Variable { path, access: VarAccess::Use, .. } if path.base == "data")
                    && matches!(to, CpgNode::Variable { path, access: VarAccess::Def, .. } if path.base == "x")
                    && (from.file(), from.line(), to.file(), to.line()) == ("use.c", 2, "real.c", 1)
            });
            let found =
                taint_reaches(&session, &[at("use.c", 2)], Some(&[at("real.c", 2)])).unwrap();
            let reached = found.reasoning.unwrap().reachability;
            if !exact || reached != Some(Reachability::Reached) {
                failures.push(format!(
                    "{scope}/{row}: exact argument edge={exact}, walk={reached:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));

    // The edit changes only C visibility. The header is C++ in both builds.
    change(
        &[
            caller,
            real,
            ("impl.h", "namespace n {\nint api(int x) { return x; }\n}\n"),
        ],
        "impl.h",
        "namespace n {\nauto api(int x) -> int { return x; }\n}\n",
    );
}
