//! The written type of a package variable declared inside `var ( .. )` (#1180).
//!
//! A test named `control_` answers the same before and after the slice; every other one
//! needs the grouped written type.

use super::test_support::build_go;
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::CallGraph;
use prism::resolution::ResolutionConfidence;
use std::path::Path;

/// `T` implements `M`; `T.Run` is line 6.
const TYPES: &str =
    "package main\n\ntype M interface{ Run(); Mine() }\ntype T struct{}\n\nfunc (T) Run()  {}\nfunc (T) Mine() {}\n";
/// `U` implements `N`, and has a `Run` of its own; `U.Run` is line 6.
const OTHER: &str = "package main\n\ntype N interface{ Run(); Only() }\ntype U struct{}\n\nfunc (*U) Run()  {}\nfunc (*U) Only() {}\n";

const T_RUN: &str = "types.go:6 exact";
const U_RUN: &str = "other.go:6 exact";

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

/// One `use.go` of package main beside `T` and `U`.
fn with_use(body: &str) -> CallGraph {
    let source = format!("package main\n\n{body}");
    build_go(&[
        ("types.go", TYPES),
        ("other.go", OTHER),
        ("use.go", &source),
    ])
}

const NOTHING: [&str; 0] = [];

#[test]
fn grouped_package_variable_dispatches() {
    let cg = with_use("var (\n\tgrouped M\n)\n\nfunc g() { grouped.Run() }\n");
    assert_eq!(answer(&cg, "g", "grouped.Run"), [T_RUN]);
}

#[test]
fn two_names_of_one_grouped_spec_dispatch() {
    let cg = with_use("var (\n\ta, b M\n)\n\nfunc f() { a.Run() }\nfunc g() { b.Run() }\n");
    assert_eq!(answer(&cg, "f", "a.Run"), [T_RUN]);
    assert_eq!(answer(&cg, "g", "b.Run"), [T_RUN]);
}

#[test]
fn grouped_variable_with_a_value_keeps_the_written_type() {
    let cg = with_use(
        "var (\n\ta M = T{}\n\tb N = &U{}\n)\n\nfunc f() { a.Run() }\nfunc g() { b.Run() }\n",
    );
    assert_eq!(answer(&cg, "f", "a.Run"), [T_RUN]);
    assert_eq!(answer(&cg, "g", "b.Run"), [U_RUN]);
}

#[test]
fn several_grouped_specs_keep_their_own_types() {
    let cg = with_use("var (\n\ta M\n\tb N\n\tc *U\n)\n\nfunc f() { a.Run() }\nfunc g() { b.Run() }\nfunc h() { c.Run() }\n");
    assert_eq!(answer(&cg, "f", "a.Run"), [T_RUN]);
    assert_eq!(answer(&cg, "g", "b.Run"), [U_RUN]);
    assert_eq!(answer(&cg, "h", "c.Run"), [U_RUN]);
}

#[test]
fn group_beside_single_declarations_dispatches() {
    let cg = with_use("var single M\n\nvar (\n\tgrouped N\n)\n\nvar other N\n\nfunc f() { single.Run() }\nfunc g() { grouped.Run() }\nfunc h() { other.Run() }\n");
    assert_eq!(answer(&cg, "f", "single.Run"), [T_RUN]);
    assert_eq!(answer(&cg, "g", "grouped.Run"), [U_RUN]);
    assert_eq!(answer(&cg, "h", "other.Run"), [U_RUN]);
}

#[test]
fn grouped_pointer_to_a_struct_dispatches() {
    let cg = with_use("var (\n\tp *U\n)\n\nfunc f() { p.Run() }\n");
    assert_eq!(answer(&cg, "f", "p.Run"), [U_RUN]);
}

#[test]
fn grouped_type_of_another_package_dispatches() {
    let cg = build_go(&[
        ("types.go", TYPES),
        ("other.go", OTHER),
        ("api/api.go", "package api\n\ntype M interface{ Run() }\n"),
        (
            "use.go",
            "package main\n\nimport \"example/api\"\n\nvar (\n\ta api.M = T{}\n)\n\nfunc f() { a.Run() }\n",
        ),
    ]);
    // `api.M` asks for `Run` alone, so both types implement it.
    assert_eq!(answer(&cg, "f", "a.Run"), [U_RUN, T_RUN]);
}

#[test]
fn a_call_before_a_later_local_is_on_the_grouped_variable() {
    let cg = with_use("var (\n\tr M\n)\n\nfunc f() {\n\tr.Run()\n\tr := &U{}\n\t_ = r\n}\n");
    assert_eq!(answer(&cg, "f", "r.Run"), [T_RUN]);
}

#[test]
fn grouped_outside_type_drops_the_unrelated_possible_target() {
    let cg = build_go(&[
        ("other.go", "package main\n\ntype X struct{}\n\nfunc (X) Lock() {}\n"),
        (
            "use.go",
            "package main\n\nimport \"sync\"\n\nvar (\n\tmu sync.Mutex\n)\n\nfunc f() { mu.Lock() }\n",
        ),
    ]);
    assert_eq!(answer(&cg, "f", "mu.Lock"), NOTHING);
}

#[test]
fn control_local_or_parameter_of_the_same_name_wins() {
    let cg = with_use(
        "var (\n\tr M\n)\n\nfunc p(r *U) { r.Run() }\nfunc l() {\n\tr := &U{}\n\tr.Run()\n}\n",
    );
    assert_eq!(answer(&cg, "p", "r.Run"), [U_RUN]);
    assert_eq!(answer(&cg, "l", "r.Run"), [U_RUN]);
}

#[test]
fn control_a_later_local_does_not_win() {
    let cg = with_use("var (\n\tr M\n)\n\nfunc f() {\n\tr.Run()\n\tr := &U{}\n\t_ = r\n}\n");
    assert!(!answer(&cg, "f", "r.Run").contains(&U_RUN.to_string()));
}

#[test]
fn control_two_types_in_opposite_builds_stay_undecided() {
    let cg = build_go(&[
        ("types.go", TYPES),
        ("other.go", OTHER),
        ("a.go", "//go:build x\n\npackage main\n\nvar (\n\tr M\n)\n"),
        ("b.go", "//go:build !x\n\npackage main\n\nvar (\n\tr N\n)\n"),
        ("use.go", "package main\n\nfunc f() { r.Run() }\n"),
    ]);
    assert_eq!(answer(&cg, "f", "r.Run"), NOTHING);
}

#[test]
fn control_variable_missing_in_the_callers_build_stays_undecided() {
    let cg = build_go(&[
        ("types.go", TYPES),
        ("other.go", OTHER),
        ("a.go", "//go:build x\n\npackage main\n\nvar (\n\tr M\n)\n"),
        (
            "use.go",
            "//go:build !x\n\npackage main\n\nfunc f() { r.Run() }\n",
        ),
    ]);
    assert_eq!(answer(&cg, "f", "r.Run"), NOTHING);
}

#[test]
fn grouped_name_without_a_written_type_has_the_type_of_its_value() {
    let cg = with_use(
        "func make_() M { return T{} }\n\nvar (\n\tr = make_()\n\ts M\n)\n\nfunc f() { r.Run() }\n",
    );
    assert!(!cg.go_package_vars.keys().any(|(_, name)| name == "r"));
    // The last reader finds it (`package_variable_test.rs`).
    assert_eq!(answer(&cg, "f", "r.Run"), [T_RUN]);
}

#[test]
fn control_blank_grouped_name_is_no_variable() {
    let cg = with_use("var (\n\t_ M = T{}\n)\n");
    assert!(!cg.go_package_vars.keys().any(|(_, name)| name == "_"));
}

#[test]
fn control_group_inside_a_function_is_no_package_variable() {
    let cg = with_use("var r N\n\nfunc setup() {\n\tvar (\n\t\tr M\n\t\ts M\n\t)\n\t_, _ = r, s\n}\n\nfunc f() { r.Run() }\nfunc g() { s.Run() }\n");
    assert!(!cg.go_package_vars.keys().any(|(_, name)| name == "s"));
    assert_eq!(answer(&cg, "f", "r.Run"), [U_RUN]);
    assert_eq!(answer(&cg, "g", "s.Run"), NOTHING);
}

/// `R.New` gives an `M`, so `c.Run` needs the type of the variable `r`.
const CHAIN: [(&str, &str); 6] = [
    ("go.mod", "module example\n\ngo 1.22\n"),
    ("types.go", TYPES),
    ("other.go", OTHER),
    ("api.go", "package main\n\ntype R interface{ New() M }\n\ntype F struct{}\n\nfunc (F) New() M { return T{} }\n"),
    ("vars.go", "package main\n\nvar (\n\tr R\n)\n"),
    ("use.go", "package main\n\nfunc f() {\n\tc := r.New()\n\tc.Run()\n}\n"),
];

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, source) in files {
        std::fs::write(root.join(path), source).expect("write Go fixture");
    }
}

/// The targets of `call` in a review whose diff touches `files`.
pub(super) fn review(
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

#[test]
fn grouped_variable_types_a_method_result_in_a_complete_package() {
    let cg = build_go(&CHAIN);
    assert_eq!(answer(&cg, "f", "c.Run"), [T_RUN]);
}

/// A method result through a package variable needs the whole package, grouped or not.
#[test]
fn control_a_part_of_the_package_keeps_the_refusal() {
    let exact = |targets: &[String]| targets.iter().any(|t| t.ends_with(" exact"));
    let root = tempfile::tempdir().unwrap();
    write(root.path(), &CHAIN);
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

#[test]
fn grouped_type_change_reaches_an_unchanged_caller_in_cached_and_partial_builds() {
    let root = tempfile::tempdir().unwrap();
    let vars = |ty: &str| format!("package main\n\nvar (\n\tr {ty}\n)\n");
    write(
        root.path(),
        &[
            ("go.mod", "module example\n\ngo 1.22\n"),
            ("types.go", TYPES),
            ("other.go", OTHER),
            ("vars.go", &vars("M")),
            ("use.go", "package main\n\nfunc f() { r.Run() }\n"),
        ],
    );
    let all = ["types.go", "other.go", "vars.go", "use.go"];
    let cache = tempfile::tempdir().unwrap();
    let call = ("f", "r.Run");
    let warm = || review(root.path(), &all, false, Some(cache.path()), call);
    assert_eq!(warm(), [T_RUN]);
    assert_eq!(warm(), [T_RUN], "full hit");
    for (ty, expected) in [("N", U_RUN), ("M", T_RUN)] {
        write(root.path(), &[("vars.go", &vars(ty))]);
        for scoped in [false, true] {
            let cold = review(root.path(), &all, scoped, None, call);
            assert_eq!(cold, [expected], "cold {ty} scoped={scoped}");
        }
        assert_eq!(warm(), [expected], "partial hit {ty}");
        assert_eq!(warm(), [expected], "full hit {ty}");
    }
}
