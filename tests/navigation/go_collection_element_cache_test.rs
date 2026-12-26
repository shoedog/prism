//! Cached and partial builds after the declarations behind a Go collection element change (#1180).

use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::{CallGraph, CallSite};
use prism::cpg::CodePropertyGraph;
use prism::cpg_cache::{self, CacheResult};
use prism::navigation::{queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

/// Line 5 is the tainted value; the two calls are on elements of the field.
const USE: &str = "package p\nimport \"strings\"\nvar _ = strings.ToUpper\nfunc f(s S) {\n\tx := \"tainted\"\n\ts.ms[0].Run(x)\n}\n\
func g(s S) {\n\tfor _, m := range s.ms {\n\t\tm.Run(\"g\")\n\t}\n}\n\
type Decoy struct{}\nfunc (Decoy) Run(v string) {\n\tprintln(v)\n}\n";

fn implementer(name: &str, mark: &str) -> String {
    format!("package p\ntype {name} struct{{}}\nfunc ({name}) Run(v string) {{\n\tprintln(v)\n}}\nfunc ({name}) {mark}() {{}}\n")
}

fn sources() -> BTreeMap<&'static str, String> {
    BTreeMap::from([
        ("go.mod", "module example\n\ngo 1.22\n".to_string()),
        (
            "types.go",
            "package p\ntype M interface {\n\tRun(string)\n\tMine()\n}\n\
             type N interface {\n\tRun(string)\n\tOther()\n}\n"
                .to_string(),
        ),
        ("t.go", implementer("T", "Mine")),
        ("u.go", implementer("U", "Other")),
        ("s.go", collection("[]M")),
        ("use.go", USE.to_string()),
        ("more.go", "package p\n".to_string()),
        ("extra_windows.go", "package p\n".to_string()),
    ])
}

fn collection(ty: &str) -> String {
    format!("package p\ntype Ms []M\ntype S struct {{\n\tms {ty}\n}}\n")
}

const T: &str = "t.go:3 exact";
const U: &str = "u.go:3 exact";
const DECOY: &str = "use.go:14 nameonly";

/// One change to one file, and the targets of each call after it.
fn steps() -> Vec<(&'static str, String, Vec<&'static str>)> {
    let second = "package p\ntype M interface {\n\tRun(string)\n}\n".to_string();
    vec![
        ("s.go", collection("[]N"), vec![U]),
        ("s.go", collection("Ms"), vec![DECOY]),
        ("s.go", collection("map[int]M"), vec![T]),
        (
            "more.go",
            implementer("V", "Mine"),
            vec!["more.go:3 exact", T],
        ),
        ("more.go", "package p\n".to_string(), vec![T]),
        ("t.go", implementer("T", "Gone"), vec![DECOY]),
        ("t.go", implementer("T", "Mine"), vec![T]),
        ("extra_windows.go", second, vec![DECOY]),
        ("extra_windows.go", "package p\n".to_string(), vec![T]),
    ]
}

/// Everything the receiver pass publishes on a site, and what the site resolves to.
type Published = (String, Vec<String>);

fn published(graph: &CallGraph, site: &CallSite) -> Published {
    let fields = format!(
        "{:?} {:?} {:?} {:?} {} {} {}",
        site.receiver_type,
        site.receiver_owner_identity,
        site.receiver_recovery,
        site.receiver_outcome,
        site.receiver_materialized,
        site.receiver_newly_recovered,
        site.receiver_local_type_shadowed,
    );
    let outcome = graph.resolve_call_site_full(site);
    let mut targets: Vec<_> = outcome
        .resolved
        .iter()
        .map(|hit| {
            let grade = format!("{:?}", hit.confidence).to_lowercase();
            format!("{}:{} {grade}", hit.target.file, hit.target.start_line)
        })
        .collect();
    targets.sort();
    targets.extend(outcome.drop.map(|drop| format!("drop {drop:?}")));
    (fields, targets)
}

/// The two calls of `use.go`, each read from `calls` and from `callers`.
fn element_calls(graph: &CallGraph) -> BTreeMap<usize, Published> {
    let wanted = |site: &&CallSite| site.caller.file == "use.go" && site.callee_name == "Run";
    let by_caller: BTreeMap<usize, Published> = graph
        .calls
        .values()
        .flatten()
        .filter(wanted)
        .map(|site| (site.line, published(graph, site)))
        .collect();
    let by_callee: BTreeMap<usize, Published> = graph.callers["Run"]
        .iter()
        .filter(wanted)
        .map(|site| (site.line, published(graph, site)))
        .collect();
    assert_eq!(by_caller, by_callee, "the two copies of a site differ");
    assert_eq!(by_caller.len(), 2);
    by_caller
}

/// The `println` lines that the value of `x` in `f` reaches.
fn witnesses(cpg: &CodePropertyGraph) -> BTreeSet<(String, usize)> {
    cpg.taint_forward(&[("use.go".to_string(), 5)])
        .iter()
        .flat_map(|path| &path.edges)
        .filter(|edge| edge.to.file != "use.go" || edge.to.line > 13)
        .map(|edge| (edge.to.file.clone(), edge.to.line))
        .collect()
}

fn check(graph: &CallGraph, targets: &[&str], step: &str) {
    for (line, (fields, found)) in element_calls(graph) {
        assert_eq!(found, targets, "{step}: line {line}: {fields}");
        let typed = fields.contains("SliceElem");
        assert_eq!(typed, targets != [DECOY], "{step}: line {line}: {fields}");
    }
}

fn write(root: &Path, files: &BTreeMap<&'static str, String>) {
    for (path, source) in files {
        std::fs::write(root.join(path), source).unwrap();
    }
}

#[test]
fn partial_review_builds_equal_cold_builds() {
    let repo = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let mut files = sources();
    write(repo.path(), &files);
    let changed: Vec<_> = files
        .keys()
        .filter(|path| path.ends_with(".go"))
        .map(|path| serde_json::json!({"file_path": path, "modify_type": "Modified", "diff_lines": []}))
        .collect();
    let diff = serde_json::json!({ "files": changed }).to_string();
    let mut cached = ReviewOptions::new(repo.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(repo.path());
    cold.no_cache = true;

    let seed_inputs = load_review_inputs(&cached, &diff).unwrap();
    let seed = build_context(&seed_inputs, &cached).unwrap();
    check(&seed.ctx.cpg.call_graph, &[T], "seed");
    assert!(witnesses(&seed.ctx.cpg).contains(&("t.go".to_string(), 4)));
    drop(seed);

    for (index, (path, source, targets)) in steps().into_iter().enumerate() {
        let step = format!("step {index} ({path})");
        files.insert(path, source);
        write(repo.path(), &files);
        let updated = load_review_inputs(&cached, &diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&updated.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &updated.scope_graph_inputs.manifest_hashes);
        assert!(
            matches!(
                cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
                CacheResult::PartialHit { changed_files, .. }
                    if changed_files == BTreeSet::from([path.to_string()])
            ),
            "{step}: not a partial hit of one file"
        );
        let rebuilt = build_context(&updated, &cached).unwrap();
        let fresh = build_context(&updated, &cold).unwrap();
        check(&fresh.ctx.cpg.call_graph, &targets, &step);
        assert_eq!(
            element_calls(&rebuilt.ctx.cpg.call_graph),
            element_calls(&fresh.ctx.cpg.call_graph),
            "{step}"
        );
        let found = witnesses(&fresh.ctx.cpg);
        assert_eq!(witnesses(&rebuilt.ctx.cpg), found, "{step}: flow");
        for (file, expected) in [("t.go", T), ("u.go", U)] {
            assert_eq!(
                found.contains(&(file.to_string(), 4)),
                targets.contains(&expected),
                "{step}: flow into {file}: {found:?}"
            );
        }
    }
}

#[test]
fn cached_navigation_builds_equal_cold_builds() {
    let repo_dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let mut files = sources();
    write(repo_dir.path(), &files);
    let mut all = vec![("s.go", collection("[]M"), vec![T])];
    all.extend(steps());
    for (index, (path, source, targets)) in all.into_iter().enumerate() {
        let step = format!("step {index} ({path})");
        files.insert(path, source);
        write(repo_dir.path(), &files);
        let repo = Arc::new(load_repo(repo_dir.path()).unwrap());
        let cold = NavigationSession {
            repo: repo.clone(),
            index: Arc::new(NavigationIndex::build(&repo)),
        };
        check(cold.index.call_graph(), &targets, &step);
        // The first build after the change, then the hit on what it stored.
        for _ in 0..2 {
            let cached = NavigationSession {
                repo: repo.clone(),
                index: Arc::new(NavigationIndex::build_cached_under(&repo, cache_dir.path())),
            };
            check(cached.index.call_graph(), &targets, &step);
            for function in ["f", "g"] {
                assert_eq!(
                    queries::callees(&cached, Some(function), Some("use.go"), None, 1).unwrap(),
                    queries::callees(&cold, Some(function), Some("use.go"), None, 1).unwrap(),
                    "{step}"
                );
            }
        }
    }
}

/// A review of a package without an import: the element and the plain variable of one interface
/// type give the same certain target, as in a full load.
#[test]
fn a_review_of_a_file_without_an_import_answers_like_a_full_load() {
    let source = "package p\ntype M interface {\n\tRun(string)\n\tMine()\n}\ntype T struct{}\nfunc (T) Run(v string) {\n\tprintln(v)\n}\nfunc (T) Mine() {}\n\
                  func f(ms []M) { ms[0].Run(\"f\") }\nfunc g(m M) { m.Run(\"g\") }\n";
    let repo = tempfile::tempdir().unwrap();
    let files = BTreeMap::from([
        ("go.mod", "module example\n\ngo 1.22\n".to_string()),
        ("use.go", source.to_string()),
    ]);
    write(repo.path(), &files);
    let full = load_repo(repo.path()).unwrap();
    let full =
        CallGraph::build_with_scope_graph_inputs(&full.files, full.scope_graph_inputs.as_ref());
    let diff = serde_json::json!({ "files": [
        {"file_path": "use.go", "modify_type": "Modified", "diff_lines": [11]}
    ]})
    .to_string();
    for scoped in [false, true] {
        let mut options = ReviewOptions::new(repo.path());
        options.no_cache = true;
        options.scoped_cpg = scoped;
        let inputs = load_review_inputs(&options, &diff).unwrap();
        let built = build_context(&inputs, &options).unwrap();
        for graph in [&full, &built.ctx.cpg.call_graph] {
            for (line, (fields, targets)) in element_calls(graph) {
                assert_eq!(
                    targets,
                    ["use.go:7 exact"],
                    "line {line}, scoped {scoped}: {fields}"
                );
            }
        }
    }
}

/// A file of the package that the review did not load could declare another type that implements
/// `M`, so the element's target stays possible, also where the file declares nothing.
#[test]
fn known_limit_a_review_of_a_part_of_the_package_leaves_the_element_possible() {
    let source = "package p\ntype M interface {\n\tRun(string)\n}\ntype T struct{}\nfunc (T) Run(v string) {}\n\
                  func f(ms []M) { ms[0].Run(\"f\") }\nfunc g(m M) { m.Run(\"g\") }\n";
    let repo = tempfile::tempdir().unwrap();
    let files = BTreeMap::from([
        ("go.mod", "module example\n\ngo 1.22\n".to_string()),
        ("use.go", source.to_string()),
        ("doc.go", "package p\n".to_string()),
    ]);
    write(repo.path(), &files);
    for (reviewed, grade) in [
        (&["use.go"][..], "nameonly"),
        (&["use.go", "doc.go"], "exact"),
    ] {
        let changed = reviewed.iter().map(|file| {
            serde_json::json!({"file_path": file, "modify_type": "Modified", "diff_lines": [1]})
        });
        let diff = serde_json::json!({ "files": changed.collect::<Vec<_>>() }).to_string();
        let mut options = ReviewOptions::new(repo.path());
        options.no_cache = true;
        let inputs = load_review_inputs(&options, &diff).unwrap();
        let built = build_context(&inputs, &options).unwrap();
        let calls = element_calls(&built.ctx.cpg.call_graph);
        assert_eq!(calls[&7].1, [format!("use.go:6 {grade}")], "element");
        assert_eq!(calls[&8].1, ["use.go:6 exact"], "plain variable");
    }
}
