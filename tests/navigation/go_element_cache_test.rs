//! A call on an element of a collection, on the result of a function, on a package variable, on an
//! instance of a generic type, on a value that writes its type, behind three written fields or on the result of a function value
//! (#1257) has the same answer without a cache, with a new one, from the CPG cache, from the call-edge sidecar
//! and after a partial rebuild.

use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use super::go_field_local_cache_test::{certain, published, session, Published};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::{CallGraph, CallSite};
use prism::cpg::CodePropertyGraph;
use prism::cpg_cache::{self, CacheResult};
use prism::navigation::{queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

const CALLS: [&str; 9] = ["Run", "Go", "End", "Top", "Var", "Gen", "Giv", "Fld", "Fun"];
/// The line of each of them in `methods`.
const LINES: [usize; 9] = [5, 9, 13, 17, 21, 25, 29, 33, 37];

/// Line 6 is the tainted value.
const USE: &str =
    "package p\n\nimport q \"example/q\"\n\nfunc f(s S, us []*q.T, h H, d D3, o Op) {\n\tx := \"tainted\"\n\t\
    s.ts[0].Run(x)\n\tfor _, t := range s.ts {\n\t\tt.Go(x)\n\t}\n\tu := us[0]\n\tu.End(x)\n\t\
    rs, _ := rows()\n\trs[0].Top(x)\n\tclient.Var(x)\n\th.Box.Next.Gen(x)\n\t(*al)(u).Giv(x)\n\td.a.b.c.Fld(x)\n\to.open().Fun(x)\n}\n";
/// The same text at the same places: only the package that `q` names is another one.
const USE_R: &str =
    "package p\n\nimport q \"example/r\"\n\nfunc f(s S, us []*q.T, h H, d D3, o Op) {\n\tx := \"tainted\"\n\t\
    s.ts[0].Run(x)\n\tfor _, t := range s.ts {\n\t\tt.Go(x)\n\t}\n\tu := us[0]\n\tu.End(x)\n\t\
    rs, _ := rows()\n\trs[0].Top(x)\n\tclient.Var(x)\n\th.Box.Next.Gen(x)\n\t(*al)(u).Giv(x)\n\td.a.b.c.Fld(x)\n\to.open().Fun(x)\n}\n";
const S: &str = "package p\n\nimport q \"example/q\"\n\ntype S struct{ ts []*q.T }\n";
const ROWS: &str =
    "package p\n\nimport q \"example/q\"\n\nfunc rows() ([]*q.T, error) { return nil, nil }\n";
/// `client` is a variable of a variable of the result of a function, each in a file without a call
/// on it.
const VARS: &str = "package p\n\nimport q \"example/q\"\n\nvar client = q.Default\n";
const DEFAULT: &str = "package q\n\nvar Default = New()\n";
const NEW: &str = "package q\n\nfunc New() *T { return nil }\n";
/// The type of the conversion, and the struct of the last of the three fields.
const AL: &str = "package p\n\nimport \"example/q\"\n\ntype al = q.T\n";
const DEEP: &str = "package p\n\nimport \"example/q\"\n\ntype D1 struct{ c *q.T }\n";
/// The function type of the field `open`.
const OPENER: &str = "package p\n\nimport q \"example/q\"\n\ntype opener func() *q.T\n";
const S_R: &str = "package p\n\nimport q \"example/r\"\n\ntype S struct{ ts []*q.T }\n";

/// The field, the generic type and its method, each in a file of its own. The method stands in
/// line 25, as in `methods`.
const HELD: &str = "package p\n\nimport q \"example/q\"\n\ntype H struct{ Box *q.Box[int] }\n";
const BOX: &str = "package q\n\ntype Box[E any] struct{ Next *Box[E] }\n";

fn box_method(package: &str, name: &str) -> String {
    let lines = "\n".repeat(24);
    format!("package {package}{lines}func (*Box[K]) {name}(v string) {{\n\tprintln(v)\n}}\n")
}

/// The methods of `*name`, each printing its value in the next line.
fn methods(package: &str, name: &str) -> String {
    let method = |call: &str| format!("\nfunc (*{name}) {call}(v string) {{\n\tprintln(v)\n}}\n");
    let all: String = CALLS.iter().map(|call| method(call)).collect();
    format!("package {package}\n\ntype {name} struct{{}}\n{all}")
}

fn sources() -> BTreeMap<&'static str, String> {
    BTreeMap::from([
        ("go.mod", "module example\n\ngo 1.22\n".to_string()),
        ("use.go", USE.to_string()),
        ("s.go", S.to_string()),
        ("rows.go", ROWS.to_string()),
        ("vars.go", VARS.to_string()),
        ("al.go", AL.to_string()),
        ("deep.go", DEEP.to_string()),
        (
            "op.go",
            "package p\n\ntype Op struct{ open opener }\n".to_string(),
        ),
        ("opener.go", OPENER.to_string()),
        (
            "deeper.go",
            "package p\n\ntype D2 struct{ b D1 }\n\ntype D3 struct{ a D2 }\n".to_string(),
        ),
        ("o.go", methods("p", "Other")),
        ("special.go", "package p\n".to_string()),
        ("ordinary.go", "package p\n".to_string()),
        ("q/q.go", methods("q", "T")),
        ("q/l.go", "package q\n".to_string()),
        ("q/default.go", DEFAULT.to_string()),
        ("q/new.go", NEW.to_string()),
        ("r/r.go", methods("r", "T")),
        ("held.go", HELD.to_string()),
        ("q/box.go", BOX.to_string()),
        ("q/gen.go", box_method("q", "Gen")),
        ("r/box.go", BOX.replace("package q", "package r")),
        ("r/gen.go", box_method("r", "Gen")),
        (
            "r/default.go",
            "package r\n\nvar Default = &T{}\n".to_string(),
        ),
    ])
}

/// One change, and the files of the certain targets of each call after it.
struct Step {
    name: &'static str,
    edits: Vec<(&'static str, String)>,
    targets: [&'static [&'static str]; 9],
}

const O: &[&str] = &["o.go"];
const Q: &[&str] = &["q/q.go"];
const R: &[&str] = &["r/r.go"];
const G: &[&str] = &["q/gen.go"];

fn base() -> Step {
    Step {
        name: "as written",
        edits: Vec::new(),
        targets: [Q, Q, Q, Q, Q, G, Q, Q, Q],
    }
}

fn steps() -> Vec<Step> {
    let changed = |name, edits: &[(&'static str, &str)], targets| Step {
        name,
        edits: edits.iter().map(|(p, s)| (*p, s.to_string())).collect(),
        targets,
    };
    let step = |name, edits: &[_], [run, go, end]: [&'static [&'static str]; 3]| {
        changed(name, edits, [run, go, end, Q, Q, G, Q, Q, Q])
    };
    let rows = |name, edits: &[_], top| changed(name, edits, [Q, Q, Q, top, Q, G, Q, Q, Q]);
    let var = |name, edits: &[_], var| changed(name, edits, [Q, Q, Q, Q, var, G, Q, Q, Q]);
    let gen = |name, edits: &[_], gen| changed(name, edits, [Q, Q, Q, Q, Q, gen, Q, Q, Q]);
    let last = |name, edits: &[_], [giv, fld]: [&'static [&'static str]; 2]| {
        changed(name, edits, [Q, Q, Q, Q, Q, G, giv, fld, Q])
    };
    let fun = |name, edits: &[_], fun| changed(name, edits, [Q, Q, Q, Q, Q, G, Q, Q, fun]);
    let without_run = methods("q", "T").replace(") Run(", ") Ran(");
    vec![
        step(
            "the field has another element type",
            &[("s.go", "package p\n\ntype S struct{ ts []*Other }\n")],
            [O, O, Q],
        ),
        step(
            "the element is an interface",
            &[(
                "s.go",
                "package p\n\ntype D interface{ Run(string); Go(string) }\n\ntype S struct{ ts []D }\n",
            )],
            [&["o.go", "q/q.go", "r/r.go"], &["o.go", "q/q.go", "r/r.go"], Q],
        ),
        step(
            "the element's name is another type under a tag",
            &[
                ("s.go", "package p\n\ntype S struct{ ts []*E }\n"),
                (
                    "special.go",
                    "//go:build special\n\npackage p\n\nimport \"example/q\"\n\ntype E = q.T\n",
                ),
                ("ordinary.go", "//go:build !special\n\npackage p\n\ntype E = Other\n"),
            ],
            [&[], &[], Q],
        ),
        step(
            "the field moves into an embed",
            &[(
                "s.go",
                "package p\n\nimport \"example/q\"\n\ntype B struct{ ts []*q.T }\n\ntype S struct{ B }\n",
            )],
            [Q, Q, Q],
        ),
        step(
            "the collection has a name in the package of its elements",
            &[
                ("s.go", "package p\n\nimport \"example/q\"\n\ntype S struct{ ts q.L }\n"),
                ("q/l.go", "package q\n\ntype L []*T\n"),
            ],
            [Q, Q, Q],
        ),
        // Only the declaration of the name changes, in a file without a call or a field.
        step(
            "the name is another collection",
            &[
                ("s.go", "package p\n\nimport \"example/q\"\n\ntype S struct{ ts q.L }\n"),
                ("q/l.go", "package q\n\nimport \"example/r\"\n\ntype L []*r.T\n"),
            ],
            [R, R, Q],
        ),
        // The elements of a generic collection are not read.
        step(
            "the collection is generic",
            &[(
                "s.go",
                "package p\n\nimport \"example/q\"\n\ntype L[E any] []E\n\ntype S struct{ ts L[*q.T] }\n",
            )],
            [&[], &[], Q],
        ),
        step(
            "the collection has a name",
            &[(
                "s.go",
                "package p\n\nimport \"example/q\"\n\ntype L []*q.T\n\ntype S struct{ ts L }\n",
            )],
            [Q, Q, Q],
        ),
        step(
            "(*T).Run has another name",
            &[("q/q.go", &without_run)],
            [&[], Q, Q],
        ),
        step(
            "the file of the field imports another package",
            &[("s.go", S_R)],
            [R, R, Q],
        ),
        step(
            "the file of the call imports another package",
            &[("use.go", USE_R)],
            [Q, Q, R],
        ),
        rows(
            "the function gives another type",
            &[("rows.go", "package p\n\nfunc rows() ([]*Other, error) { return nil, nil }\n")],
            O,
        ),
        rows(
            "the file of the function imports another package",
            &[("rows.go", &ROWS.replace("example/q", "example/r"))],
            R,
        ),
        rows(
            "the function is another one under a tag",
            &[
                ("rows.go", "package p\n"),
                (
                    "special.go",
                    "//go:build special\n\npackage p\n\nimport \"example/q\"\n\n\
                     func rows() ([]*q.T, error) { return nil, nil }\n",
                ),
                (
                    "ordinary.go",
                    "//go:build !special\n\npackage p\n\nfunc rows() ([]*Other, error) { return nil, nil }\n",
                ),
            ],
            &[],
        ),
        var(
            "the variable has another written type",
            &[("vars.go", "package p\n\nvar client *Other\n")],
            O,
        ),
        var(
            "the variable has another value",
            &[("vars.go", "package p\n\nvar client = &Other{}\n")],
            O,
        ),
        var(
            "the file of the variable imports another package",
            &[("vars.go", &VARS.replace("example/q", "example/r"))],
            R,
        ),
        var(
            "the variable of the other package has another type",
            &[("q/default.go", "package q\n\nimport \"example/r\"\n\nvar Default *r.T\n")],
            R,
        ),
        var(
            "the function that gives its value has another result",
            &[("q/new.go", "package q\n\nimport \"example/r\"\n\nfunc New() *r.T { return nil }\n")],
            R,
        ),
        var(
            "the variable holds an interface",
            &[(
                "vars.go",
                "package p\n\nimport \"example/q\"\n\nvar client interface{ Var(string) } = q.Default\n",
            )],
            &[],
        ),
        var(
            "the variable is another one under a tag",
            &[
                ("vars.go", "package p\n"),
                ("special.go", &format!("//go:build special\n\n{VARS}")),
                ("ordinary.go", "//go:build !special\n\npackage p\n\nvar client = &Other{}\n"),
            ],
            &[],
        ),
        gen(
            "the field is an instance of another package",
            &[("held.go", &HELD.replace("example/q", "example/r"))],
            &["r/gen.go"],
        ),
        gen(
            "the field of the generic type has a plain type",
            &[("q/box.go", "package q\n\ntype Box[E any] struct{ Next *T }\n")],
            Q,
        ),
        gen(
            "the field of the generic type is what the type argument says",
            &[("q/box.go", "package q\n\ntype T2 struct{}\n\ntype Box[T any] struct{ Next *T }\n")],
            &[],
        ),
        gen(
            "the method of the generic type has another name",
            &[("q/gen.go", &box_method("q", "Gone"))],
            &[],
        ),
        gen(
            "the method of the generic type is another one under a tag",
            &[
                ("q/gen.go", &format!("//go:build special\n\n{}", box_method("q", "Gen"))),
                ("q/l.go", &format!("//go:build !special\n\n{}", box_method("q", "Gen"))),
            ],
            &[],
        ),
        last(
            "the type of the conversion is another one",
            &[("al.go", "package p\n\ntype al = Other\n")],
            [O, Q],
        ),
        last(
            "the type of the conversion is another one under a tag",
            &[
                ("al.go", "package p\n"),
                ("special.go", &format!("//go:build special\n\n{AL}")),
                ("ordinary.go", "//go:build !special\n\npackage p\n\ntype al = Other\n"),
            ],
            [&[], Q],
        ),
        last(
            "the third field has another type",
            &[("deep.go", "package p\n\ntype D1 struct{ c *Other }\n")],
            [Q, O],
        ),
        last(
            "the struct of the third field is another one under a tag",
            &[
                ("deep.go", "package p\n"),
                ("special.go", &format!("//go:build special\n\n{DEEP}")),
                (
                    "ordinary.go",
                    "//go:build !special\n\npackage p\n\ntype D1 struct{ c *Other }\n",
                ),
            ],
            [Q, &[]],
        ),
        fun(
            "the function type gives another type",
            &[("opener.go", "package p\n\ntype opener func() *Other\n")],
            O,
        ),
        fun(
            "the file of the function type imports another package",
            &[("opener.go", &OPENER.replace("example/q", "example/r"))],
            R,
        ),
        fun(
            "the function type gives two results",
            &[("opener.go", "package p\n\ntype opener func() (*Other, error)\n")],
            &[],
        ),
        fun(
            "the function type is another one under a tag",
            &[
                ("opener.go", "package p\n"),
                ("special.go", &format!("//go:build special\n\n{OPENER}")),
                (
                    "ordinary.go",
                    "//go:build !special\n\npackage p\n\ntype opener func() *Other\n",
                ),
            ],
            &[],
        ),
    ]
}

/// Each step's edits, then the files as written again, each with the files that changed.
fn sequence() -> Vec<Step> {
    let original = sources();
    let mut out = Vec::new();
    for step in steps() {
        let undo = step
            .edits
            .iter()
            .map(|(path, _)| (*path, original[path].clone()))
            .collect();
        out.push(step);
        out.push(Step {
            edits: undo,
            ..base()
        });
    }
    out
}

/// The calls of `use.go`, each read from `calls` and from `callers`.
fn element_calls(graph: &CallGraph) -> BTreeMap<String, Published> {
    let wanted = |site: &&CallSite| {
        site.caller.file == "use.go" && CALLS.contains(&site.callee_name.as_str())
    };
    let row = |site: &CallSite| (site.callee_name.clone(), published(graph, site));
    let by_caller: BTreeMap<_, _> = graph
        .calls
        .values()
        .flatten()
        .filter(wanted)
        .map(row)
        .collect();
    let by_callee: BTreeMap<_, _> = CALLS
        .iter()
        .flat_map(|name| graph.callers.get(*name).into_iter().flatten())
        .filter(wanted)
        .map(row)
        .collect();
    assert_eq!(by_caller, by_callee, "the two copies of a site differ");
    assert_eq!(by_caller.len(), CALLS.len());
    by_caller
}

fn check(graph: &CallGraph, step: &Step) {
    let calls = element_calls(graph);
    for ((call, files), line) in CALLS.iter().zip(step.targets).zip(LINES) {
        let expected: Vec<_> = files.iter().map(|f| format!("{f}:{line} exact")).collect();
        assert_eq!(certain(&calls[*call]), expected, "{}: {calls:?}", step.name);
    }
}

/// The lines of other files that the value of `x` in `f` reaches.
fn witnesses(cpg: &CodePropertyGraph) -> BTreeSet<(String, usize)> {
    cpg.taint_forward(&[("use.go".to_string(), 6)])
        .iter()
        .flat_map(|path| &path.edges)
        .filter(|edge| edge.to.file != "use.go")
        .map(|edge| (edge.to.file.clone(), edge.to.line))
        .collect()
}

/// The parameter and the `println` of every certain target of `step`.
fn printed(step: &Step) -> BTreeSet<(String, usize)> {
    let rows = step.targets.iter().zip(LINES);
    rows.flat_map(|(files, line)| files.iter().map(move |f| (f, line)))
        .flat_map(|(f, line)| [line, line + 1].map(|line| (f.to_string(), line)))
        .collect()
}

fn write(root: &Path, files: &BTreeMap<&'static str, String>) {
    for (path, source) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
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
    check(&seed.ctx.cpg.call_graph, &base());
    assert_eq!(witnesses(&seed.ctx.cpg), printed(&base()));
    drop(seed);

    for step in sequence() {
        let touched: BTreeSet<String> = step.edits.iter().map(|(p, _)| p.to_string()).collect();
        files.extend(step.edits.iter().cloned());
        write(repo.path(), &files);
        let name = step.name;
        let updated = load_review_inputs(&cached, &diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&updated.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &updated.scope_graph_inputs.manifest_hashes);
        let load = || cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path());
        let CacheResult::PartialHit { changed_files, .. } = load() else {
            panic!("{name}: no partial hit");
        };
        assert!(
            changed_files.is_subset(&touched),
            "{name}: {changed_files:?}"
        );

        let fresh = build_context(&updated, &cold).unwrap();
        check(&fresh.ctx.cpg.call_graph, &step);
        assert_eq!(witnesses(&fresh.ctx.cpg), printed(&step), "{name}");
        // The partial rebuild, then what it stored.
        for from in ["the rebuild", "the CPG cache"] {
            let built = build_context(&updated, &cached).unwrap();
            assert_eq!(
                element_calls(&built.ctx.cpg.call_graph),
                element_calls(&fresh.ctx.cpg.call_graph),
                "{name}: from {from}"
            );
            assert_eq!(
                witnesses(&built.ctx.cpg),
                printed(&step),
                "{name}: from {from}"
            );
            assert!(matches!(load(), CacheResult::Hit(_)), "{name}: not stored");
        }
    }
}

/// What the edge queries of `f` and of the targets say, compared whole.
fn queried(session: &NavigationSession) -> Vec<String> {
    let from_f = queries::callees(session, Some("f"), Some("use.go"), None, 1).unwrap();
    let mut out = vec![format!("{from_f:?}")];
    for (name, file) in CALLS
        .iter()
        .flat_map(|name| ["o.go", "q/q.go", "r/r.go"].map(|file| (*name, file)))
    {
        let to = queries::callers(session, Some(name), Some(file), None, 1);
        out.push(format!("{:?}", to.map_err(|e| format!("{e:?}"))));
    }
    out
}

#[test]
fn cached_navigation_builds_equal_cold_builds() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");

    let repo_dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let mut files = sources();
    for step in std::iter::once(base()).chain(sequence()) {
        files.extend(step.edits.iter().cloned());
        write(repo_dir.path(), &files);
        let name = step.name;
        let repo = Arc::new(load_repo(repo_dir.path()).unwrap());
        let cold = session(&repo, NavigationIndex::build(&repo));
        check(cold.index.call_graph(), &step);
        // The first build after the change, then the hit on what it stored.
        for hit in [false, true] {
            let index = NavigationIndex::build_cached_under(&repo, cache_dir.path());
            let cached = session(&repo, index);
            assert_eq!(
                element_calls(cached.index.call_graph()),
                element_calls(cold.index.call_graph()),
                "{name}"
            );
            assert_eq!(queried(&cached), queried(&cold), "{name}");
            assert_eq!(
                cached.index.call_edges_loaded_from_cache(),
                Some(hit),
                "{name}: the call edges"
            );
        }
    }
}
