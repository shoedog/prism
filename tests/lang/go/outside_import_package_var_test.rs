//! A plain import from outside the repository no longer hides a package variable (#1180).
//!
//! Go rejects a package that both declares a name and imports under it, so such an import of
//! unknown package name cannot be what the receiver denotes. A test named `control_` answers the
//! same before and after the slice; every other one needs it.

use super::test_support::{build_go, load_graph};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::CallGraph;
use prism::resolution::ResolutionConfidence;
use std::path::Path;

/// `T` implements `M`; `T.Run` is line 6.
const TYPES: &str =
    "package main\n\ntype M interface{ Run(); Mine() }\ntype T struct{}\n\nfunc (T) Run()  {}\nfunc (T) Mine() {}\n";
/// `U` implements `N`, and has a `Run` of its own; `U.Run` is line 6.
const OTHER: &str = "package main\n\ntype N interface{ Run(); Only() }\ntype U struct{}\n\nfunc (*U) Run()  {}\nfunc (*U) Only() {}\n";
/// `R.New` gives an `M`, so `c.Run` needs the type of the variable of type `R`; `F.New` is line 6.
const API: &str = "package main\n\ntype R interface{ New() M }\ntype F struct{}\n\nfunc (F) New() M { return T{} }\n";
/// `S.New` gives an `N`, so a local or a parameter of type `S` answers with `U.Run`.
const LOCAL: &str = "package main\n\ntype S struct{}\n\nfunc (S) New() N { return &U{} }\n";

const T_RUN: &str = "types.go:6 exact";
const U_RUN: &str = "other.go:6 exact";
const F_NEW: &str = "api.go:6 exact";
const NOTHING: [&str; 0] = [];

const VAR: &str = "var runner R\n";
/// Both forms of the call on the result, and the call on the variable itself.
const CALLS: &str =
    "func f() {\n\tc := runner.New()\n\tc.Run()\n}\n\nfunc g() { runner.New().Run() }\n";

/// The targets of the one call spelled `call` in `caller`, as sorted `file:line grade`.
fn answer(cg: &CallGraph, caller: &str, call: &str) -> Vec<String> {
    let mut sites = cg.calls.values().flatten().filter(|site| {
        site.caller.name == caller
            && format!(
                "{}.{}",
                site.qualifier.as_deref().unwrap_or(""),
                site.callee_name
            ) == call
    });
    let site = sites
        .next()
        .unwrap_or_else(|| panic!("no call {call} in {caller}"));
    assert!(sites.next().is_none(), "two calls {call} in {caller}");
    let mut targets: Vec<_> = cg
        .resolve_call_site_full(site)
        .resolved
        .iter()
        .map(|r| {
            let grade = match r.confidence {
                ResolutionConfidence::Exact => "exact",
                ResolutionConfidence::NameOnly => "nameonly",
            };
            format!("{}:{} {grade}", r.target.file, r.target.start_line)
        })
        .collect();
    targets.sort();
    targets
}

/// `use.go` of package main beside the types, with `head` above the calls.
fn build(head: &str, extra: &[(&str, &str)]) -> CallGraph {
    let source = format!("package main\n\n{head}\n{CALLS}");
    let mut files = vec![
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("types.go", TYPES),
        ("other.go", OTHER),
        ("api.go", API),
        ("use.go", &source),
    ];
    files.extend_from_slice(extra);
    build_go(&files)
}

/// The variable in the caller's own file, and in a sibling of it.
fn both_places(import: &str, extra: &[(&str, &str)]) -> [(&'static str, CallGraph); 2] {
    let vars = format!("package main\n\n{VAR}");
    let mut sibling: Vec<(&str, &str)> = vec![("vars.go", &vars)];
    sibling.extend_from_slice(extra);
    [
        ("same file", build(&format!("{import}\n{VAR}"), extra)),
        ("sibling file", build(import, &sibling)),
    ]
}

/// The call on the variable and both calls on the result of its method.
fn assert_typed(cg: &CallGraph, at: &str) {
    assert_eq!(answer(cg, "f", "runner.New"), [F_NEW], "{at}");
    assert_eq!(answer(cg, "f", "c.Run"), [T_RUN], "{at}");
    assert_eq!(answer(cg, "g", "runner.New().Run"), [T_RUN], "{at}");
}

/// Neither call on the result gets a certain target.
fn assert_refused(cg: &CallGraph, at: &str) {
    for (caller, call) in [("f", "c.Run"), ("g", "runner.New().Run")] {
        let targets = answer(cg, caller, call);
        assert!(
            !targets.iter().any(|t| t.ends_with(" exact")),
            "{at} {call}: {targets:?}"
        );
    }
}

#[test]
fn result_of_method_on_package_variable_with_outside_import() {
    for import in [
        "",
        "import \"testing\"\n",
        "import (\n\t\"testing\"\n\n\t\"example.org/dep/v2\"\n)\n",
    ] {
        for (place, cg) in both_places(import, &[]) {
            assert_typed(&cg, &format!("{place}: {import:?}"));
        }
    }
}

/// The last segment of a path says nothing of the package name. The call on the variable
/// itself reads the spelled import map, another reader, and is not asserted here.
#[test]
fn outside_import_whose_path_ends_in_the_variables_name() {
    for (place, cg) in both_places("import \"example.org/runner\"\n", &[]) {
        assert_eq!(answer(&cg, "f", "c.Run"), [T_RUN], "{place}");
        assert_eq!(answer(&cg, "g", "runner.New().Run"), [T_RUN], "{place}");
    }
}

/// A field chain starts at the variable, then the method result.
#[test]
fn field_of_package_variable_with_outside_import() {
    let box_ = "package main\n\ntype Box struct{ r R }\n\nvar box Box\n";
    let use_ =
        "package main\n\nimport \"testing\"\n\nfunc f() {\n\tc := box.r.New()\n\tc.Run()\n}\n";
    let cg = build_go(&[
        ("types.go", TYPES),
        ("other.go", OTHER),
        ("api.go", API),
        ("box.go", box_),
        ("use.go", use_),
    ]);
    assert_eq!(answer(&cg, "f", "c.Run"), [T_RUN]);
}

#[test]
fn control_dot_import_refuses() {
    for import in [
        "import . \"strings\"\n",
        "import (\n\t. \"strings\"\n\t\"testing\"\n)\n",
    ] {
        for (place, cg) in both_places(import, &[]) {
            assert_refused(&cg, &format!("{place}: {import:?}"));
        }
    }
}

/// A file with `import "C"` is built with cgo only, and the variable is in every build of it,
/// so the pseudo package refuses the name `C` alone.
#[test]
fn control_cgo_import_refuses() {
    let source = "package main\n\nimport \"C\"\n\nfunc f() { C.New().Run() }\n";
    let cg = build_go(&[
        ("types.go", TYPES),
        ("other.go", OTHER),
        ("api.go", API),
        ("vars.go", "package main\n\nvar C R\n"),
        ("use.go", source),
    ]);
    let targets = answer(&cg, "f", "C.New().Run");
    assert!(
        !targets.iter().any(|t| t.ends_with(" exact")),
        "{targets:?}"
    );
}

#[test]
fn control_damaged_import_refuses() {
    // A path that is not read, a path that is no plain one, and a spec that does not parse.
    for import in [
        "import \"te\\x73ting\"\n",
        "import \"example.org/_hidden\"\n",
        "import (\n\t\"testing\"\n\tbroken broken\n)\n",
    ] {
        for (place, cg) in both_places(import, &[]) {
            assert_refused(&cg, &format!("{place}: {import:?}"));
        }
    }
    // A repository package of which a file cannot say its name.
    let damaged = [("dep/dep.go", "func broken( {\n")];
    for (place, cg) in both_places("import \"example/dep\"\n", &damaged) {
        assert_refused(&cg, &format!("{place}: damaged package"));
    }
}

/// `import "testing"` above `body`, with a package variable `runner` in a sibling.
fn shadowing(body: &str) -> CallGraph {
    let source = format!("package main\n\nimport \"testing\"\n\n{body}");
    let vars = format!("package main\n\n{VAR}");
    build_go(&[
        ("types.go", TYPES),
        ("other.go", OTHER),
        ("api.go", API),
        ("local.go", LOCAL),
        ("vars.go", &vars),
        ("use.go", &source),
    ])
}

#[test]
fn control_local_receiver_wins() {
    let cg = shadowing("func f() {\n\trunner := S{}\n\tc := runner.New()\n\tc.Run()\n}\n");
    assert_eq!(answer(&cg, "f", "c.Run"), [U_RUN]);
    // A local whose type is not read gives no way back to the package variable.
    let cg = shadowing("func f(x any) {\n\trunner := x\n\tc := runner.New()\n\tc.Run()\n}\n");
    let targets = answer(&cg, "f", "c.Run");
    assert!(
        !targets.iter().any(|t| t.ends_with(" exact")),
        "{targets:?}"
    );
}

#[test]
fn control_parameter_named_like_the_variable() {
    let cg = shadowing("func f(runner S) {\n\tc := runner.New()\n\tc.Run()\n}\n");
    assert_eq!(answer(&cg, "f", "c.Run"), [U_RUN]);
}

#[test]
fn control_declaration_misses_callers_build() {
    let var = format!("//go:build x\n\npackage main\n\n{VAR}");
    let source = format!("package main\n\nimport \"testing\"\n\n{CALLS}");
    let graph = |vars: &[(&str, &str)]| {
        let mut files = vec![
            ("types.go", TYPES),
            ("other.go", OTHER),
            ("api.go", API),
            ("use.go", source.as_str()),
        ];
        files.extend_from_slice(vars);
        build_go(&files)
    };
    assert_refused(&graph(&[("vars.go", &var)]), "one build");
    // A test build alone declares it, so a normal build can import the name here.
    let test_only = format!("package main\n\n{VAR}");
    assert_refused(&graph(&[("vars_test.go", &test_only)]), "test file");
}

fn assert_bom_build_constraint(header: &str) {
    let caller = "package main\nimport \"log\"\nfunc main() { log.SetFlags(0); log.Default().Print(\"stdlib method\") }\n";
    let model = format!(
        "{header}\n\npackage main\ntype Factory struct{{}}\ntype Result struct{{}}\n\
         var log Factory\nfunc (Factory) Default() Result {{ return Result{{}} }}\n\
         func (Result) Print(string) {{ println(\"local method\") }}\n"
    );
    for prefix in ["", "\u{feff}"] {
        let cg = build_go(&[
            ("go.mod", "module example.org/demo\n\ngo 1.26\n"),
            ("tool.go", caller),
            ("model.go", &format!("{prefix}{model}")),
        ]);
        let targets = answer(&cg, "main", "log.Default().Print");
        assert!(
            !targets.iter().any(|t| t.ends_with(" exact")),
            "header={header:?}, prefix={prefix:?}: {targets:?}"
        );
    }
}

#[test]
fn bom_preserves_go_build_constraint() {
    assert_bom_build_constraint("//go:build other");
}

#[test]
fn bom_preserves_plus_build_constraint() {
    assert_bom_build_constraint("// +build other");
}

/// Declarations of one type in opposite builds cover the caller together.
#[test]
fn opposite_builds_cover_the_caller_together() {
    let var = |tag: &str| format!("//go:build {tag}\n\npackage main\n\n{VAR}");
    let (a, b) = (var("x"), var("!x"));
    let cg = build("import \"testing\"\n", &[("a.go", &a), ("b.go", &b)]);
    assert_typed(&cg, "sibling");
}

#[test]
fn control_known_import_of_that_name() {
    // An alias, and a repository package whose clause, not its path, is the name.
    let other = [("x/x.go", "package runner\n\nfunc New() {}\n")];
    for (import, extra) in [
        ("import runner \"testing\"\n", &[][..]),
        ("import \"example/x\"\n", &other[..]),
        (
            "import (\n\t\"testing\"\n\n\t\"example/x\"\n)\n",
            &other[..],
        ),
    ] {
        for (place, cg) in both_places(import, extra) {
            assert_refused(&cg, &format!("{place}: {import:?}"));
        }
    }
}

/// A `replace` to a directory with another module line, and a `go.mod` without a module
/// line: the package can be in the repository, so the import is not one from outside it.
#[test]
fn control_import_that_leads_into_the_repository_refuses() {
    let source = format!("package main\n\nimport \"example.org/dep\"\n\n{CALLS}");
    let vars = format!("package main\n\n{VAR}");
    let replaced =
        "module example\n\ngo 1.22\n\nrequire example.org/dep v0.0.0\n\nreplace example.org/dep => ./dep\n";
    for (place, manifests) in [
        (
            "replace",
            &[
                ("go.mod", replaced),
                ("dep/go.mod", "module example.org/other\n\ngo 1.22\n"),
            ][..],
        ),
        ("no module line", &[("go.mod", "go 1.22\n")][..]),
    ] {
        let mut files = vec![
            ("types.go", TYPES),
            ("other.go", OTHER),
            ("api.go", API),
            ("vars.go", vars.as_str()),
            ("use.go", source.as_str()),
            ("dep/dep.go", "package dep\n"),
            // Without a module path the trailing segments name this directory.
            ("example.org/dep/x.go", "package dep\n"),
        ];
        files.extend_from_slice(manifests);
        assert_refused(&build_go(&files), place);
    }
}

/// A field chain reaches the package variable by another binding, and an alias of its name
/// refuses there too.
#[test]
fn control_alias_of_the_name_refuses_a_field_chain() {
    let box_ = "package main\n\ntype Box struct{ r R }\n\nvar box Box\n";
    let use_ =
        "package main\n\nimport box \"testing\"\n\nfunc f() {\n\tc := box.r.New()\n\tc.Run()\n}\n";
    let cg = build_go(&[
        ("types.go", TYPES),
        ("other.go", OTHER),
        ("api.go", API),
        ("box.go", box_),
        ("use.go", use_),
    ]);
    assert_eq!(answer(&cg, "f", "c.Run"), NOTHING);
}

/// An input that was not read behind an import path: it may be the package of that name.
#[cfg(unix)]
#[test]
fn control_lost_file_of_an_imported_package_refuses() {
    let root = tempfile::tempdir().unwrap();
    let source = format!("package main\n\nimport \"example/dep\"\n\n{CALLS}");
    let vars = format!("package main\n\n{VAR}");
    std::fs::create_dir(root.path().join("dep")).unwrap();
    write(
        root.path(),
        &[
            ("go.mod", "module example\n\ngo 1.22\n"),
            ("types.go", TYPES),
            ("other.go", OTHER),
            ("api.go", API),
            ("vars.go", &vars),
            ("use.go", &source),
            ("dep/dep.go", "package dep\n"),
        ],
    );
    std::os::unix::fs::symlink("dep.go", root.path().join("dep/lost.go")).unwrap();
    assert_refused(&load_graph(root.path()), "lost file");
}

/// The variable's type is read whole in its own package; the caller's package is not.
#[test]
fn type_of_another_package_needs_the_callers_package_read_whole() {
    let api = "package api\n\ntype M interface{ Run(); Mine() }\ntype R interface{ New() M }\n\ntype F struct{}\n\nfunc (F) New() M { return nil }\n";
    let source = "package main\n\nimport (\n\t\"testing\"\n\n\t\"example/api\"\n)\n\nvar runner api.R\n\nfunc f() {\n\tc := runner.New()\n\tc.Run()\n}\n";
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("api")).unwrap();
    write(
        root.path(),
        &[
            ("go.mod", "module example\n\ngo 1.22\n"),
            ("types.go", TYPES),
            ("other.go", OTHER),
            ("api/api.go", api),
            ("use.go", source),
        ],
    );
    let call = ("f", "c.Run");
    let whole = review(
        root.path(),
        &["types.go", "other.go", "api/api.go", "use.go"],
        false,
        None,
        call,
    );
    assert!(whole.contains(&T_RUN.to_string()), "{whole:?}");
    let part = review(
        root.path(),
        &["types.go", "api/api.go", "use.go"],
        false,
        None,
        call,
    );
    assert!(!part.iter().any(|t| t.ends_with(" exact")), "{part:?}");
}

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, source) in files {
        std::fs::write(root.join(path), source).expect("write Go fixture");
    }
}

/// The targets of `call` in a review whose diff touches `files`.
fn review(
    root: &Path,
    files: &[&str],
    scoped: bool,
    cache: Option<&Path>,
    call: (&str, &str),
) -> Vec<String> {
    let changed: Vec<_> = files
        .iter()
        .map(|f| serde_json::json!({"file_path": f, "modify_type": "Modified", "diff_lines": [3]}))
        .collect();
    let mut opts = ReviewOptions::new(root);
    opts.scoped_cpg = scoped;
    opts.cache_dir = cache.map(Path::to_path_buf);
    let diff = serde_json::json!({ "files": changed }).to_string();
    let inputs = load_review_inputs(&opts, &diff).unwrap();
    let built = build_context(&inputs, &opts).unwrap();
    answer(&built.ctx.cpg.call_graph, call.0, call.1)
}

const FILES: [&str; 5] = ["types.go", "other.go", "api.go", "vars.go", "use.go"];

fn repository(vars: &str, import: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let source = format!("package main\n\n{import}\n{CALLS}");
    write(
        root.path(),
        &[
            ("go.mod", "module example\n\ngo 1.22\n"),
            ("types.go", TYPES),
            ("other.go", OTHER),
            ("api.go", API),
            ("vars.go", vars),
            ("use.go", &source),
        ],
    );
    root
}

#[test]
fn control_package_not_fully_read() {
    let root = repository(&format!("package main\n\n{VAR}"), "import \"testing\"\n");
    let exact = |targets: &[String]| targets.iter().any(|t| t.ends_with(" exact"));
    let repo = prism::repo_loader::load_repo(root.path()).unwrap();
    let mut files = repo.files.clone();
    files.remove("other.go").expect("loaded sibling");
    let cg = CallGraph::build_with_scope_graph_inputs(&files, repo.scope_graph_inputs.as_ref());
    let targets = answer(&cg, "f", "c.Run");
    assert!(!exact(&targets), "{targets:?}");
    let part = ["types.go", "api.go", "vars.go", "use.go"];
    for scoped in [false, true] {
        let targets = review(root.path(), &part, scoped, None, ("f", "c.Run"));
        assert!(!exact(&targets), "scoped={scoped}: {targets:?}");
    }
}

/// The caller is cached, then an import is added to its file. The first state has no unnamed
/// import anywhere, so a review does not read the directory whole and every build of it
/// answers the same: nothing.
#[test]
fn import_added_to_the_caller_is_the_same_cold_cached_and_partial() {
    const CHILD: &str = "PRISM_OUTSIDE_IMPORT_CACHE_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "outside_import_package_var_test::import_added_to_the_caller_is_the_same_cold_cached_and_partial",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        let hits: Vec<_> = stderr
            .lines()
            .filter(|line| {
                line.starts_with("CPG cache partial hit:")
                    || line.starts_with("CPG loaded from cache")
            })
            .collect();
        assert_eq!(
            hits,
            [
                "CPG cache partial hit: 1 of 5 files changed, rebuilding incrementally",
                "CPG loaded from cache (5 files)",
            ]
            .repeat(3),
            "{stderr}"
        );
        return;
    }
    let root = repository(&format!("package main\n\n{VAR}"), "");
    let cache = tempfile::tempdir().unwrap();
    let call = ("f", "c.Run");
    let warm = || review(root.path(), &FILES, false, Some(cache.path()), call);
    assert_eq!(warm(), review(root.path(), &FILES, false, None, call));
    for (import, expected) in [
        ("import \"testing\"\n", &[T_RUN][..]),
        ("import . \"strings\"\n", &[][..]),
        ("import \"testing\"\n", &[T_RUN][..]),
    ] {
        let source = format!("package main\n\n{import}\n{CALLS}");
        write(root.path(), &[("use.go", &source)]);
        for scoped in [false, true] {
            let cold = review(root.path(), &FILES, scoped, None, call);
            assert_eq!(cold, expected, "cold {import:?} scoped={scoped}");
        }
        assert_eq!(warm(), expected, "partial hit {import:?}");
        assert_eq!(warm(), expected, "full hit {import:?}");
    }
}
