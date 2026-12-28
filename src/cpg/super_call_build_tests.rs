//! Cold, stored and partial builds agree on `super.m()` calls in TypeScript and Java (#1331).

use super::{CodePropertyGraph, CpgContext, CpgEdge};
use crate::ast::ParsedFile;
use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
use crate::data_flow::VarAccessKind;
use crate::diff::DiffInput;
use crate::languages::Language;
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};

type Sources = BTreeMap<String, String>;

fn sources(files: &[(&str, &str)]) -> Sources {
    let mut out: Sources = files
        .iter()
        .map(|&(path, text)| (path.to_owned(), text.to_owned()))
        .collect();
    let extension = files[0].0.rsplit('.').next().unwrap();
    for i in 0..10 {
        out.insert(format!("extra{i}.{extension}"), "// out of scope\n".into());
    }
    out
}

fn parse(sources: &Sources) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|(path, text)| {
            let language = Language::from_path(path).unwrap();
            let file = ParsedFile::parse(path, text, language).unwrap();
            (path.clone(), file)
        })
        .collect()
}

/// `file:line kind` of every target of the call in the file `child`, and `file formal` for each
/// parameter of another file that its argument flows into.
fn snapshot(cpg: &CodePropertyGraph, child: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let graph = &cpg.call_graph;
    let sites = graph.calls.values().flatten();
    let targets = sites
        .filter(|site| site.caller.file == child && site.callee_name == "run")
        .flat_map(|site| graph.resolve_call_site_full(site).resolved)
        .map(|r| {
            format!(
                "{}:{} {}",
                r.target.file,
                r.target.start_line,
                r.kind.as_str()
            )
        })
        .collect();
    let flows = cpg
        .graph
        .edge_references()
        .filter(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)));
    let formals = flows
        .filter_map(|edge| {
            let from = cpg.to_var_location(edge.source())?;
            let to = cpg.to_var_location(edge.target())?;
            (from.file == child && to.file != child && to.kind == VarAccessKind::Def)
                .then(|| format!("{} {}", to.file, to.path.base))
        })
        .collect();
    (targets, formals)
}

/// `files[0]` holds the call. `path` then gets `text`; each state is `file:line` and the formal.
fn check(files: &[(&str, &str)], path: &str, text: &str, before: [&str; 2], after: [&str; 2]) {
    let child = files[0].0;
    let expected = |[target, formal]: [&str; 2]| match target {
        "" => Default::default(),
        _ => (
            BTreeSet::from([format!("{target} super_call")]),
            [formal]
                .iter()
                .filter(|f| !f.is_empty())
                .map(|f| format!("{} {f}", target.split(':').next().unwrap()))
                .collect(),
        ),
    };
    let original = sources(files);
    let mut edited = original.clone();
    edited.insert(path.to_owned(), text.to_owned());
    let cache = tempfile::tempdir().unwrap();
    let first = CodePropertyGraph::build(&parse(&original));
    assert_eq!(snapshot(&first, child), expected(before), "{path}: before");
    save_cache(&first, &compute_file_hashes(&original), false, cache.path()).unwrap();

    let hashes = compute_file_hashes(&edited);
    let parsed = parse(&edited);
    let cold = CodePropertyGraph::build(&parsed);
    assert_eq!(snapshot(&cold, child), expected(after), "{path}: cold");
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&hashes, false, cache.path())
    else {
        panic!("{path}: expected a partial hit");
    };
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &parsed,
        None,
    );
    assert_eq!(
        snapshot(&partial, child),
        expected(after),
        "{path}: partial"
    );
    let updated = tempfile::tempdir().unwrap();
    save_cache(&partial, &hashes, false, updated.path()).unwrap();
    let CacheResult::Hit(stored) = load_cache(&hashes, false, updated.path()) else {
        panic!("{path}: expected a stored hit");
    };
    assert_eq!(snapshot(&stored, child), expected(after), "{path}: stored");
}

const TS: [(&str, &str); 3] = [
    ("a.ts", "import { Mid } from \"./mid\";\nexport class A extends Mid {\n  run(v) { return super.run(v); }\n}\n"),
    ("mid.ts", "import { Base } from \"./base\";\nexport class Mid extends Base {}\n"),
    ("base.ts", "export class Base {\n  run(x) { return x; }\n}\n"),
];
const JAVA: [(&str, &str); 3] = [
    (
        "p/A.java",
        "package p;\nclass A extends Mid {\n  int run(int v) { return super.run(v); }\n}\n",
    ),
    ("p/Mid.java", "package p;\nclass Mid extends Base {}\n"),
    (
        "p/Base.java",
        "package p;\nclass Base {\n  int run(int x) { return x; }\n}\n",
    ),
];

#[test]
fn super_call_edits_in_the_files_above_match_cold() {
    let ts = ["base.ts:2", "x"];
    // Arguments of Java calls flow into no parameter, whatever the call.
    let java = ["p/Base.java:3", ""];
    // The base renames its parameter; the class between gets the method; the base goes away.
    check(
        &TS,
        "base.ts",
        "export class Base {\n  run(y) { return y; }\n}\n",
        ts,
        ["base.ts:2", "y"],
    );
    check(
        &TS,
        "mid.ts",
        "import { Base } from \"./base\";\nexport class Mid extends Base {\n  other() {}\n  run(z) { return z; }\n}\n",
        ts,
        ["mid.ts:4", "z"],
    );
    check(&TS, "base.ts", "export class Other {}\n", ts, ["", ""]);
    check(
        &JAVA,
        "p/Mid.java",
        "package p;\nclass Mid extends Base {\n  int run(int z) { return z; }\n}\n",
        java,
        ["p/Mid.java:3", ""],
    );
    check(
        &JAVA,
        "p/Base.java",
        "package p;\nclass Other {}\n",
        java,
        ["", ""],
    );
}

/// A review loads the files with a method of the called name. Without the class between, the base
/// is not reached (a limit); the own method is no target either.
#[test]
fn super_call_in_a_scoped_build_has_no_own_method() {
    for (files, base, target) in [(TS, "base.ts", 2), (JAVA, "p/Base.java", 3)] {
        for with_mid in [true, false] {
            let mut diff =
                format!("--- a/{base}\n+++ b/{base}\n@@ -{target} +{target} @@\n-old\n+new\n");
            if with_mid {
                let mid = files[1].0;
                diff += &format!("--- a/{mid}\n+++ b/{mid}\n@@ -1 +1 @@\n-old\n+new\n");
            }
            let parsed = parse(&sources(&files));
            let scoped =
                CpgContext::build_scoped(&parsed, &DiffInput::parse_unified_diff(&diff), None);
            let scope = &scoped.scope.as_ref().expect("a scoped build").scoped_files;
            assert!(scope.contains(files[0].0) && scope.contains(files[1].0) == with_mid);
            let expected = match with_mid {
                true => BTreeSet::from([format!("{base}:{target} super_call")]),
                false => BTreeSet::new(),
            };
            assert_eq!(
                snapshot(&scoped.cpg, files[0].0).0,
                expected,
                "{base} {with_mid}"
            );
        }
    }
}
