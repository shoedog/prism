//! A promoted Go method has one decision (#1257): the promotion snapshot's view names the
//! method, for a typed receiver and for the method's own receiver.
//!
//! Every program declares an unrelated type with the same method. With `PRISM_GO_VET` set, each
//! program that compiles is also checked with `go vet`.

use super::test_support::{build_go, load_graph};
use prism::call_graph::{CallGraph, CallSite};
use prism::resolution::{ResolutionConfidence, ResolutionKind};

/// Run `go vet` over the program when `PRISM_GO_VET` is set; `tags` are its build tags.
fn vet(sources: &[(&str, &str)], tags: &str) {
    if std::env::var_os("PRISM_GO_VET").is_none() {
        return;
    }
    let root = tempfile::tempdir().expect("temporary Go module");
    write_module(root.path(), sources);
    let output = std::process::Command::new("go")
        .args(["vet", "-tags", tags, "./..."])
        .current_dir(root.path())
        .output()
        .expect("run go vet");
    assert!(
        output.status.success(),
        "go vet -tags {tags}: {}\n{sources:#?}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn write_module(root: &std::path::Path, sources: &[(&str, &str)]) {
    std::fs::write(root.join("go.mod"), "module example\n\ngo 1.22\n").expect("go.mod");
    for (path, source) in sources {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("fixture directory");
        std::fs::write(path, source).expect("fixture");
    }
}

/// A program that compiles.
pub(super) fn program(sources: &[(&str, &str)]) -> CallGraph {
    vet(sources, "");
    build_go(sources)
}

/// A program that compiles with each of these tag lists.
fn tagged_program(sources: &[(&str, &str)], tags: &[&str]) -> CallGraph {
    for tags in tags {
        vet(sources, tags);
    }
    build_go(sources)
}

/// The program as a review sees it when `missing` is not loaded.
pub(super) fn partial_program(sources: &[(&str, &str)], missing: &str) -> CallGraph {
    vet(sources, "");
    let root = tempfile::tempdir().expect("temporary Go module");
    write_module(root.path(), sources);
    let mut repo = prism::repo_loader::load_repo(root.path()).expect("load fixture");
    repo.files.remove(missing).expect("the file was loaded");
    CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref())
}

fn site<'a>(cg: &'a CallGraph, file: &str, caller: &str, callee: &str) -> &'a CallSite {
    let mut sites = cg.calls.values().flatten().filter(|site| {
        site.caller.file == file && site.caller.name == caller && site.callee_name == callee
    });
    let site = sites
        .next()
        .unwrap_or_else(|| panic!("no call of {callee} in {caller} of {file}"));
    assert!(
        sites.next().is_none(),
        "two calls of {callee} in {caller} of {file}"
    );
    site
}

/// Every target of the call with its grade, or why it has none.
fn answer(cg: &CallGraph, file: &str, caller: &str, callee: &str) -> String {
    let outcome = cg.resolve_call_site_full(site(cg, file, caller, callee));
    let mut targets: Vec<_> = outcome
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
    match outcome.drop {
        Some(reason) if targets.is_empty() => format!("drop {reason:?}"),
        _ => targets.join(", "),
    }
}

/// One certain target, reached through an embedded field.
fn assert_promoted(cg: &CallGraph, file: &str, caller: &str, callee: &str, target: &str) {
    assert_eq!(
        answer(cg, file, caller, callee),
        format!("{target} exact"),
        "{caller} of {file}"
    );
    let outcome = cg.resolve_call_site_full(site(cg, file, caller, callee));
    assert_eq!(outcome.resolved[0].kind, ResolutionKind::EmbeddedPromotion);
}

const NO_SELECTOR: &str = "drop ConcreteReceiverNoSelector";
const DEFERRED: &str = "drop ConcreteReceiverPromotedDeferred";
const UNKNOWN: &str = "drop UnknownName";

/// An unrelated type with `M`, `Sync` and `String`.
const Z: (&str, &str) = (
    "z/z.go",
    "package z\n\ntype Other struct{}\n\nfunc (*Other) M() {}\n\nfunc (*Other) Sync() {}\n\nfunc (*Other) String() string { return \"\" }\n",
);
/// Package `q`: `D` with `M` (line 5).
const Q: (&str, &str) = (
    "q/q.go",
    "package q\n\ntype D struct{}\n\nfunc (*D) M() {}\n",
);

// Typed receivers: no target before.

/// go-redis: a pointer to a base struct beside an embedded function type.
#[test]
fn embedded_function_type() {
    let a = "package a\n\ntype cmdable func(s string) error\n\nfunc (c cmdable) Ping() {}\n\ntype baseClient struct{}\n\ntype Client struct {\n\t*baseClient\n\tcmdable\n}\n\nfunc use(c *Client) { c.Ping() }\n";
    let z = "package z\n\ntype Other struct{}\n\nfunc (*Other) Ping() {}\n";
    let cg = program(&[("a/a.go", a), ("z/z.go", z)]);
    assert_promoted(&cg, "a/a.go", "use", "Ping", "a/a.go:5");
}

#[test]
fn embedded_struct_of_another_package_as_value_and_pointer() {
    let a = "package a\n\nimport \"example/q\"\n\ntype S struct{ *q.D }\n\nfunc value(s S) { s.M() }\n\nfunc pointer(s *S) { s.M() }\n";
    let cg = program(&[("a/a.go", a), Q, Z]);
    assert_promoted(&cg, "a/a.go", "value", "M", "q/q.go:5");
    assert_promoted(&cg, "a/a.go", "pointer", "M", "q/q.go:5");
}

#[test]
fn two_levels_across_packages() {
    let a =
        "package a\n\nimport \"example/b\"\n\ntype S struct{ b.Mid }\n\nfunc use(s S) { s.M() }\n";
    let b = "package b\n\nimport \"example/q\"\n\ntype Mid struct{ *q.D }\n";
    let cg = program(&[("a/a.go", a), ("b/b.go", b), Q, Z]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:5");
}

#[test]
fn grouped_package_variable_of_a_client() {
    let q = "package q\n\ntype cmdable func(s string) error\n\nfunc (c cmdable) Ping() {}\n\ntype base struct{}\n\ntype Client struct {\n\t*base\n\tcmdable\n}\n";
    let a = "package a\n\nimport \"example/q\"\n\nvar (\n\tn int\n\tc *q.Client\n)\n\nfunc use() { c.Ping() }\n";
    let z = "package z\n\ntype Other struct{}\n\nfunc (*Other) Ping() {}\n";
    let cg = program(&[("a/a.go", a), ("q/q.go", q), ("z/z.go", z)]);
    assert_promoted(&cg, "a/a.go", "use", "Ping", "q/q.go:5");
}

#[test]
fn alias_of_the_struct() {
    let a = "package a\n\nimport \"example/q\"\n\ntype S struct{ *q.D }\n\ntype A = S\n\nfunc use(s *A) { s.M() }\n";
    let cg = program(&[("a/a.go", a), Q, Z]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:5");
}

#[test]
fn embedded_alias_of_a_type_of_another_package() {
    let a = "package a\n\nimport \"example/q\"\n\ntype QA = q.D\n\ntype S struct{ QA }\n\nfunc use(s S) { s.M() }\n";
    let cg = program(&[("a/a.go", a), Q, Z]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:5");
}

#[test]
fn private_method_of_an_embedded_function_type() {
    let a = "package a\n\ntype hook func()\n\nfunc (h hook) ping() {}\n\ntype S struct{ hook }\n\nfunc use(s S) { s.ping() }\n";
    let z = "package z\n\ntype Other struct{}\n\nfunc (Other) ping() {}\n";
    let cg = program(&[("a/a.go", a), ("z/z.go", z)]);
    assert_promoted(&cg, "a/a.go", "use", "ping", "a/a.go:5");
}

/// A type outside the files at the depth of the method cannot declare it too.
const SYNCER: (&str, &str) = (
    "q/q.go",
    "package q\n\ntype Syncer struct{}\n\nfunc (Syncer) Sync() {}\n",
);

#[test]
fn outside_types_beside_the_method() {
    let a = "package a\n\nimport (\n\t\"bytes\"\n\t\"io\"\n\n\t\"example/q\"\n)\n\ntype S struct {\n\t*bytes.Buffer\n\tio.Closer\n\tq.Syncer\n}\n\nfunc use(s S) { s.Sync() }\n";
    let cg = program(&[("a/a.go", a), SYNCER, Z]);
    assert_promoted(&cg, "a/a.go", "use", "Sync", "q/q.go:5");
}

#[test]
fn outside_type_deeper_than_the_method() {
    let a = "package a\n\nimport (\n\t\"sync\"\n\n\t\"example/q\"\n)\n\ntype low struct{ *sync.Mutex }\n\ntype S struct {\n\tq.D\n\tlow\n}\n\nfunc use(s *S) { s.M() }\n";
    let cg = program(&[("a/a.go", a), Q, Z]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:5");
}

// Own receivers: no target before.

#[test]
fn own_receiver_promoted_from_another_package() {
    let a = "package a\n\nimport \"example/q\"\n\ntype S struct{ *q.D }\n\nfunc (s *S) Own() { s.M() }\n\nfunc (s *S) Closure() { func() { s.M() }() }\n";
    let cg = program(&[("a/a.go", a), Q, Z]);
    assert_promoted(&cg, "a/a.go", "Own", "M", "q/q.go:5");
    assert_promoted(&cg, "a/a.go", "Closure", "M", "q/q.go:5");
}

const HELPER: (&str, &str) = (
    "a/a.go",
    "package a\n\nimport \"example/q\"\n\ntype Helper struct{ q.D }\n\nfunc (h *Helper) Own() { h.M() }\n",
);

#[test]
fn own_receiver_beside_a_namesake_with_its_own_method() {
    let z = (
        "z/z.go",
        "package z\n\ntype Helper struct{}\n\nfunc (*Helper) M() {}\n",
    );
    let cg = program(&[HELPER, Q, z]);
    assert_promoted(&cg, "a/a.go", "Own", "M", "q/q.go:5");
}

#[test]
fn own_receiver_beside_a_namesake_that_promotes() {
    let z = (
        "z/z.go",
        "package z\n\ntype zbase struct{}\n\nfunc (zbase) M() {}\n\ntype Helper struct{ zbase }\n",
    );
    let cg = program(&[HELPER, Q, z]);
    assert_promoted(&cg, "a/a.go", "Own", "M", "q/q.go:5");
}

#[test]
fn own_receiver_with_an_outside_type_beside_the_method() {
    let a = "package a\n\nimport (\n\t\"bytes\"\n\n\t\"example/q\"\n)\n\ntype S struct {\n\t*bytes.Buffer\n\tq.Syncer\n}\n\nfunc (s *S) Own() { s.Sync() }\n";
    let cg = program(&[("a/a.go", a), SYNCER, Z]);
    assert_promoted(&cg, "a/a.go", "Own", "Sync", "q/q.go:5");
}

// A wrong certain target goes: `Leaf.M` was certain below a nearer method.

const SHALLOW: &str = "package q\n\ntype Shallow struct{}\n\nfunc (Shallow) M() {}\n";

/// `Leaf.M` two levels down (line 7 of `a/a.go`), `q.<nearer>` one level down.
fn leaf_below(nearer: &str, method: &str) -> String {
    // `_ =` keeps go vet quiet about an unused result.
    let (import, result, body, used) = match nearer {
        "*bytes.Buffer" => ("bytes", " string", " return \"\" ", "_ = "),
        _ => ("example/q", "", "", ""),
    };
    format!(
        "package a\n\nimport \"{import}\"\n\ntype Leaf struct{{}}\n\nfunc (Leaf) {method}(){result} {{{body}}}\n\ntype Mid struct{{ Leaf }}\n\ntype N struct {{\n\tMid\n\t{nearer}\n}}\n\nfunc use(n N) {{ {used}n.{method}() }}\n\nfunc (n N) Own() {{ {used}n.{method}() }}\n"
    )
}

#[test]
fn shallower_foreign_method_wins() {
    let a = leaf_below("q.Shallow", "M");
    let cg = program(&[("a/a.go", &a), ("q/q.go", SHALLOW), Z]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:5");
    assert_promoted(&cg, "a/a.go", "Own", "M", "q/q.go:5");
}

fn assert_leaf_only_possible(cg: &CallGraph, method: &str) {
    for caller in ["use", "Own"] {
        assert_eq!(
            answer(cg, "a/a.go", caller, method),
            "a/a.go:7 nameonly",
            "{caller}"
        );
    }
}

#[test]
fn shallower_foreign_function_field() {
    let a = leaf_below("q.Shallow", "M");
    let q = "package q\n\ntype Shallow struct{ M func() }\n";
    let cg = program(&[("a/a.go", &a), ("q/q.go", q), Z]);
    assert_leaf_only_possible(&cg, "M");
}

#[test]
fn outside_type_above_a_local_method() {
    let a = leaf_below("*bytes.Buffer", "String");
    let cg = program(&[("a/a.go", &a), Z]);
    assert_leaf_only_possible(&cg, "String");
}

#[test]
fn shallower_foreign_interface() {
    let a = leaf_below("q.I", "M");
    let q = "package q\n\ntype I interface{ M() }\n";
    let cg = program(&[("a/a.go", &a), ("q/q.go", q), Z]);
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), DEFERRED);
    assert_eq!(answer(&cg, "a/a.go", "Own", "M"), UNKNOWN);
}

#[test]
fn shallower_method_of_one_build() {
    let a = leaf_below("q.Shallow", "M");
    let cg = tagged_program(
        &[
            ("a/a.go", &a),
            ("q/q.go", "package q\n\ntype Shallow struct{}\n"),
            (
                "q/m.go",
                "//go:build x\n\npackage q\n\nfunc (Shallow) M() {}\n",
            ),
            Z,
        ],
        &["", "x"],
    );
    assert_leaf_only_possible(&cg, "M");
}

// Test files: the view answers for the normal build only.

const HOOKED_A: &str = "package a\n\nimport \"example/q\"\n\ntype Hook func()\n\ntype Mid struct{ *q.D }\n\ntype S struct {\n\tMid\n\tHook\n}\n\nfunc use(s S) { s.M() }\n";
const EXTERNAL_CALLER: &str =
    "package a_test\n\nimport \"example/a\"\n\nfunc external(s a.S) { s.M() }\n";

#[test]
fn test_method_on_the_way_stops_the_test_callers() {
    let cg = program(&[
        ("a/a.go", HOOKED_A),
        (
            "a/a_test.go",
            "package a\n\nfunc (Hook) M() {}\n\nfunc internal(s S) { s.M() }\n",
        ),
        ("a/ext_test.go", EXTERNAL_CALLER),
        Q,
        Z,
    ]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:5");
    assert_eq!(answer(&cg, "a/a_test.go", "internal", "M"), NO_SELECTOR);
    assert_eq!(answer(&cg, "a/ext_test.go", "external", "M"), NO_SELECTOR);
}

#[test]
fn test_callers_without_a_test_method() {
    let cg = program(&[
        ("a/a.go", HOOKED_A),
        ("a/a_test.go", "package a\n\nfunc internal(s S) { s.M() }\n"),
        ("a/ext_test.go", EXTERNAL_CALLER),
        Q,
        Z,
    ]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:5");
    assert_promoted(&cg, "a/a_test.go", "internal", "M", "q/q.go:5");
    assert_promoted(&cg, "a/ext_test.go", "external", "M", "q/q.go:5");
}

#[test]
fn test_field_on_the_way_stops_the_test_caller() {
    let a = "package a\n\nimport \"example/q\"\n\ntype S struct {\n\t*q.D\n\textra\n}\n\nfunc use(s S) { s.M() }\n";
    let test = "package a\n\nfunc internal(s S) { s.M() }\n";
    let extra = "package a\n\ntype extra struct{}\n";
    let cg = program(&[
        ("a/a.go", a),
        ("a/a_test.go", test),
        ("a/extra.go", extra),
        Q,
        Z,
    ]);
    assert_promoted(&cg, "a/a_test.go", "internal", "M", "q/q.go:5");
}

/// A `_test.go` file on the way needs a `_test.go` caller.
#[test]
fn test_file_on_the_way_needs_a_test_caller() {
    let a = "package a\n\nimport \"example/q\"\n\nfunc use() {}\n\nvar _ = q.D{}\n";
    let test = "package a\n\nimport \"example/q\"\n\ntype S struct{ *q.D }\n\nfunc internal(s S) { s.M() }\n";
    let cg = program(&[("a/a.go", a), ("a/a_test.go", test), Q, Z]);
    assert_promoted(&cg, "a/a_test.go", "internal", "M", "q/q.go:5");
}

// A field of a parameter: the lookup by the field type's bare name asks the view too.

#[test]
fn promoted_method_on_an_embedded_field_of_a_parameter() {
    let a = "package a\n\nimport \"example/q\"\n\ntype B struct{ *q.D }\n\ntype S struct{ *B }\n\nfunc use(s *S) { s.B.M() }\n";
    let cg = program(&[("a/a.go", a), Q, Z]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:5");
}

#[test]
fn nearer_method_on_an_embedded_field_of_a_parameter() {
    let a = "package a\n\nimport \"example/q\"\n\ntype Leaf struct{}\n\nfunc (Leaf) M() {}\n\ntype Mid struct{ Leaf }\n\ntype B struct {\n\tMid\n\tq.Shallow\n}\n\ntype S struct{ *B }\n\nfunc use(s *S) { s.B.M() }\n";
    let cg = program(&[("a/a.go", a), ("q/q.go", SHALLOW), Z]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:5");
}

/// Control: the field's type declares the method itself.
#[test]
fn own_method_on_an_embedded_field_of_a_parameter() {
    let a = "package a\n\nimport \"example/q\"\n\ntype B struct{ *q.D }\n\nfunc (B) M() {}\n\ntype S struct{ *B }\n\nfunc use(s *S) { s.B.M() }\n";
    let cg = program(&[("a/a.go", a), Q, Z]);
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), "a/a.go:7 exact");
}

// Builds: the files on the way must cover the caller's build.

const Q_X: (&str, &str) = (
    "q/q.go",
    "//go:build x\n\npackage q\n\ntype D struct{}\n\nfunc (*D) M() {}\n",
);

#[test]
fn caller_build_covers_the_files_on_the_way() {
    for (line, tags) in [("x", "x"), ("x && y", "x,y")] {
        let a = format!(
            "//go:build {line}\n\npackage a\n\nimport \"example/q\"\n\ntype S struct{{ *q.D }}\n\nfunc use(s S) {{ s.M() }}\n"
        );
        let cg = tagged_program(&[("a/a.go", &a), Q_X, Z], &[tags]);
        assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:7");
    }
}

#[test]
fn caller_build_outside_the_method_build() {
    let a =
        "package a\n\nimport \"example/q\"\n\ntype S struct{ *q.D }\n\nfunc use(s S) { s.M() }\n";
    let q = [
        ("q/q.go", "package q\n\ntype D struct{}\n"),
        ("q/m.go", "//go:build x\n\npackage q\n\nfunc (*D) M() {}\n"),
    ];
    let cg = tagged_program(&[("a/a.go", a), q[0], q[1], Z], &["x"]);
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), NO_SELECTOR);
}

#[test]
fn embed_declared_once_per_build() {
    let a = "package a\n\ntype S struct{ Mid }\n\nfunc use(s S) { s.M() }\n";
    let x = "//go:build x\n\npackage a\n\nimport \"example/q\"\n\ntype Mid struct{ *q.D }\n";
    let nx = "//go:build !x\n\npackage a\n\nimport \"example/q\"\n\ntype Mid struct{ *q.E }\n";
    let e = "package q\n\ntype E struct{}\n\nfunc (*E) M() {}\n";
    let cg = tagged_program(
        &[
            ("a/a.go", a),
            ("a/x.go", x),
            ("a/nx.go", nx),
            Q,
            ("q/e.go", e),
            Z,
        ],
        &["", "x"],
    );
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), NO_SELECTOR);
}

// Complete packages.

#[test]
fn package_not_fully_read() {
    let a = "package a\n\nimport \"example/q\"\n\ntype S struct{ *q.D }\n\nfunc use(s S) { s.M() }\n\nfunc (s S) Own() { s.M() }\n";
    let other = ("q/other.go", "package q\n\nfunc Other() {}\n");
    let cg = partial_program(&[("a/a.go", a), Q, other, Z], "q/other.go");
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), NO_SELECTOR);
    assert_eq!(answer(&cg, "a/a.go", "Own", "M"), UNKNOWN);
}

/// A sibling embed one level above the method is not on the way, yet its package must be read.
#[test]
fn package_of_a_shallower_embed_not_fully_read() {
    let a = "package a\n\nimport (\n\t\"example/p\"\n\t\"example/q\"\n)\n\ntype Mid struct{ *q.D }\n\ntype S struct {\n\tMid\n\tp.T\n}\n\nfunc use(s S) { s.M() }\n";
    let p = ("p/p.go", "package p\n\ntype T struct{}\n");
    let other = ("p/other.go", "package p\n\nfunc Other() {}\n");
    let cg = partial_program(&[("a/a.go", a), p, other, Q, Z], "p/other.go");
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), NO_SELECTOR);
    let cg = program(&[("a/a.go", a), p, other, Q, Z]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:5");
}

// Controls: the same answers before and after.

#[test]
fn control_outside_interface_beside_a_local_method() {
    let a = "package a\n\nimport \"io\"\n\ntype meter struct{}\n\nfunc (*meter) M() {}\n\ntype S struct {\n\tio.Reader\n\t*meter\n}\n\nfunc use(s S) { s.M() }\n\nfunc (s S) Own() { s.M() }\n";
    let cg = program(&[("a/a.go", a), Z]);
    assert_promoted(&cg, "a/a.go", "use", "M", "a/a.go:7");
    assert_promoted(&cg, "a/a.go", "Own", "M", "a/a.go:7");
}

const PRIVATE_Q: (&str, &str) = (
    "q/q.go",
    "package q\n\ntype T struct{}\n\nfunc (T) m() {}\n",
);

/// `q.T.m` is invisible in `a`: beside, below and above `Leaf.m` (line 7).
fn private_program(embeds: &str) -> CallGraph {
    let a = format!(
        "package a\n\nimport \"example/q\"\n\ntype Leaf struct{{}}\n\nfunc (Leaf) m() {{}}\n\ntype Wrap struct{{ q.T }}\n\ntype Low struct{{ Leaf }}\n\ntype S struct {{ {embeds} }}\n\nfunc use(s S) {{ s.m() }}\n\nfunc (s S) Own() {{ s.m() }}\n"
    );
    let z = (
        "z/z.go",
        "package z\n\ntype Other struct{}\n\nfunc (Other) m() {}\n",
    );
    program(&[("a/a.go", &a), PRIVATE_Q, z])
}

#[test]
fn control_private_method_of_another_package_beside_below_or_above() {
    for embeds in ["Leaf; q.T", "Leaf; Wrap", "Low; q.T"] {
        let cg = private_program(embeds);
        assert_promoted(&cg, "a/a.go", "use", "m", "a/a.go:7");
        assert_promoted(&cg, "a/a.go", "Own", "m", "a/a.go:7");
    }
}

/// A namesake `S` elsewhere sends the parameter to the snapshot, which compared names as
/// text and bound the invisible `q.T.m`, the nearer one by depth.
#[test]
fn private_method_of_another_package_is_not_bound() {
    let a = "package a\n\nimport \"example/q\"\n\ntype Leaf struct{}\n\nfunc (Leaf) m() {}\n\ntype Low struct{ Leaf }\n\ntype S struct {\n\tLow\n\tq.T\n}\n\nfunc use(s S) { s.m() }\n";
    let z = (
        "z/z.go",
        "package z\n\ntype S struct{}\n\nfunc (S) m() {}\n",
    );
    let cg = program(&[("a/a.go", a), PRIVATE_Q, z]);
    assert_eq!(answer(&cg, "a/a.go", "use", "m"), DEFERRED);
}

#[test]
fn control_own_method_and_own_function_field_win() {
    let a = "package a\n\ntype Leaf struct{}\n\nfunc (Leaf) M() {}\n\ntype S struct {\n\tLeaf\n\tM func()\n}\n\ntype T struct{ Leaf }\n\nfunc (T) M() {}\n\nfunc field(s S) { s.M() }\n\nfunc method(t T) { t.M() }\n\nfunc (s S) Own() { s.M() }\n\nfunc (t T) Mine() { t.M() }\n";
    let cg = program(&[("a/a.go", a), Z]);
    assert_eq!(answer(&cg, "a/a.go", "field", "M"), "drop ExternalReceiver");
    assert_eq!(answer(&cg, "a/a.go", "method", "M"), "a/a.go:14 exact");
    assert_eq!(answer(&cg, "a/a.go", "Own", "M"), UNKNOWN);
    assert_eq!(answer(&cg, "a/a.go", "Mine", "M"), "a/a.go:14 exact");
}

#[test]
fn control_embedded_interface() {
    let a = "package a\n\ntype I interface{ M() }\n\ntype impl struct{}\n\nfunc (impl) M() {}\n\ntype S struct{ I }\n\nfunc use(s S) { s.M() }\n";
    let cg = program(&[("a/a.go", a), Z]);
    assert_eq!(
        answer(&cg, "a/a.go", "use", "M"),
        "a/a.go:7 exact, z/z.go:5 exact"
    );
    let outcome = cg.resolve_call_site_full(site(&cg, "a/a.go", "use", "M"));
    assert!(outcome
        .resolved
        .iter()
        .all(|r| r.kind == ResolutionKind::InterfaceDispatch));
}

#[test]
fn control_result_of_a_promoted_method() {
    let a = "package a\n\ntype R struct{}\n\nfunc (R) M() {}\n\ntype base struct{}\n\nfunc (base) Make() R { return R{} }\n\ntype S struct{ base }\n\nfunc use(s S) { s.Make().M() }\n";
    let cg = program(&[("a/a.go", a), Z]);
    assert_promoted(&cg, "a/a.go", "use", "Make", "a/a.go:9");
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), "a/a.go:5 exact");
}

/// Two suppliers on one level, or two paths to one type: Go rejects the call. The older
/// lookup by name made the first one certain.
#[test]
fn ambiguous_calls_are_never_exact() {
    let a = "package a\n\nimport \"example/q\"\n\ntype L struct{}\n\nfunc (L) M() {}\n\ntype S struct {\n\tL\n\t*q.D\n}\n\ntype A struct{ *q.D }\n\ntype B struct{ *q.D }\n\ntype T struct {\n\tA\n\tB\n}\n\nfunc both(s S) { s.M() }\n\nfunc twice(t T) { t.M() }\n\nfunc (s S) Both() { s.M() }\n\nfunc (t T) Twice() { t.M() }\n";
    let cg = build_go(&[("a/a.go", a), Q, Z]);
    assert_eq!(answer(&cg, "a/a.go", "both", "M"), "a/a.go:7 nameonly");
    assert_eq!(answer(&cg, "a/a.go", "Both", "M"), "a/a.go:7 nameonly");
    assert_eq!(answer(&cg, "a/a.go", "twice", "M"), NO_SELECTOR);
    assert_eq!(answer(&cg, "a/a.go", "Twice", "M"), UNKNOWN);
}

// Known limits.

/// The file that declares the shallower method is not loaded, so both readers miss it.
#[test]
fn known_limit_missing_sibling() {
    let a = leaf_below("q.Shallow", "M");
    let cg = partial_program(
        &[
            ("a/a.go", &a),
            ("q/q.go", "package q\n\ntype Shallow struct{}\n"),
            ("q/m.go", "package q\n\nfunc (Shallow) M() {}\n"),
            Z,
        ],
        "q/m.go",
    );
    assert_promoted(&cg, "a/a.go", "use", "M", "a/a.go:7");
    assert_promoted(&cg, "a/a.go", "Own", "M", "a/a.go:7");
}

/// The interface arm answers first, with other implementers beside `D.M`.
#[test]
fn known_limit_embedded_interface_below_the_method() {
    let a = "package a\n\nimport \"example/q\"\n\ntype I interface{ M() }\n\ntype Mid struct{ I }\n\ntype S struct {\n\tMid\n\tq.D\n}\n\nfunc use(s *S) { s.M() }\n";
    let cg = program(&[("a/a.go", a), Q, Z]);
    assert_eq!(
        answer(&cg, "a/a.go", "use", "M"),
        "q/q.go:5 exact, z/z.go:5 exact"
    );
}

#[test]
fn known_limit_generic_embed_and_defined_struct() {
    let a = "package a\n\ntype G[T any] struct{}\n\nfunc (G[T]) M() {}\n\ntype Leaf struct{}\n\nfunc (Leaf) M() {}\n\ntype h struct{ Leaf }\n\ntype H h\n\ntype S struct{ G[int] }\n\ntype T struct{ H }\n\nfunc generic(s S) { s.M() }\n\nfunc defined(t T) { t.M() }\n";
    let cg = program(&[("a/a.go", a), Z]);
    assert_eq!(answer(&cg, "a/a.go", "generic", "M"), NO_SELECTOR);
    assert_eq!(answer(&cg, "a/a.go", "defined", "M"), NO_SELECTOR);
}

/// A method declared once per build on an embedded type hides all its methods, and in one
/// package the other call falls from certain to possible.
#[test]
fn known_limit_method_per_build_on_an_embedded_type() {
    let a = "package a\n\ntype Leaf struct{}\n\nfunc (Leaf) Same() {}\n\ntype S struct{ Leaf }\n\nfunc use(s S) {\n\ts.M()\n\ts.Same()\n}\n";
    let x = "//go:build x\n\npackage a\n\nfunc (Leaf) M() {}\n";
    let nx = "//go:build !x\n\npackage a\n\nfunc (Leaf) M() {}\n";
    let cg = tagged_program(
        &[("a/a.go", a), ("a/x.go", x), ("a/nx.go", nx), Z],
        &["", "x"],
    );
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), DEFERRED);
    assert_eq!(answer(&cg, "a/a.go", "use", "Same"), "a/a.go:5 nameonly");
}

/// Load the program from disk once more: nothing in these tests depends on build order.
#[test]
fn control_answers_are_stable_across_loads() {
    let a =
        "package a\n\nimport \"example/q\"\n\ntype S struct{ *q.D }\n\nfunc use(s S) { s.M() }\n";
    let root = tempfile::tempdir().expect("temporary Go module");
    write_module(root.path(), &[("a/a.go", a), Q, Z]);
    let first = answer(&load_graph(root.path()), "a/a.go", "use", "M");
    assert_eq!(
        answer(&load_graph(root.path()), "a/a.go", "use", "M"),
        first
    );
}

const PARTIAL_INTERFACE: &str = "type Leaf interface{ Extra() }\ntype Outer interface{ Mid }\n";
const BASE: &str = "type Base struct{}\nfunc (Base) M() {}\n";
const MID_X: (&str, &str) = (
    "v/mid_x.go",
    "//go:build x\n\npackage v\n\ntype Mid interface{ Leaf }\n",
);
const MID_Y: (&str, &str) = (
    "v/mid_y.go",
    "//go:build y && !x\n\npackage v\n\ntype Mid interface{ Leaf }\n",
);
const PARTIAL_CALL: &str =
    "//go:build x || y\n\npackage u\n\nimport \"example/v\"\n\nfunc use(w v.W) { w.M() }\n";
const NAMESAKE_W: (&str, &str) = ("z/z.go", "package z\n\ntype W struct{}\nfunc (W) M() {}\n");

fn partial_interface_program(types: &str) -> CallGraph {
    let v = format!("package v\n\n{PARTIAL_INTERFACE}\n{BASE}\n{types}\n");
    tagged_program(
        &[
            ("v/v.go", &v),
            ("u/u.go", PARTIAL_CALL),
            MID_X,
            MID_Y,
            NAMESAKE_W,
        ],
        &["x", "y"],
    )
}

#[test]
fn repair_r1_method_beside_partial_interface() {
    let cg = partial_interface_program("type W struct{ Outer; Base }");
    assert_promoted(&cg, "u/u.go", "use", "M", "v/v.go:7");
}

#[test]
fn repair_r2_typed_own_and_field_calls_beside_partial_interface() {
    let v = format!(
        "package v\n\n{PARTIAL_INTERFACE}\n{BASE}\n\
        type W struct{{ Outer; Base }}\ntype S struct{{ *W }}\n"
    );
    let calls = "//go:build x || y\n\npackage v\n\nfunc use(w W) { w.M() }\nfunc (w W) own() { w.M() }\nfunc field(s S) { s.W.M() }\n";
    let cg = tagged_program(
        &[
            ("v/v.go", &v),
            ("v/calls.go", calls),
            MID_X,
            MID_Y,
            NAMESAKE_W,
        ],
        &["x", "y"],
    );
    let callers = ["use", "own", "field"];
    assert_eq!(
        callers.map(|caller| answer(&cg, "v/calls.go", caller, "M")),
        ["v/v.go:7 exact"; 3]
    );
    for caller in callers {
        assert_promoted(&cg, "v/calls.go", caller, "M", "v/v.go:7");
    }
}

#[test]
fn repair_r3_method_above_partial_interface() {
    let cg = partial_interface_program("type W struct{ Two; Base }\ntype Two struct{ Outer }");
    assert_promoted(&cg, "u/u.go", "use", "M", "v/v.go:7");
}

#[test]
fn repair_r4_interface_method_hides_deeper_method() {
    let v = format!(
        "package v\n\nimport \"example/q\"\n\n{BASE}\n\
        type W struct{{ q.Outer; In }}\ntype In struct{{ Base }}\n"
    );
    let cg = tagged_program(
        &[
            ("v/v.go", &v),
            ("u/u.go", PARTIAL_CALL),
            (
                "q/q.go",
                "package q\n\ntype Leaf interface{ Extra() }\ntype Outer interface{ Mid; M() }\n",
            ),
            (
                "q/mid_x.go",
                "//go:build x\n\npackage q\n\ntype Mid interface{ Leaf }\n",
            ),
            (
                "q/mid_y.go",
                "//go:build y && !x\n\npackage q\n\ntype Mid interface{ Leaf }\n",
            ),
            NAMESAKE_W,
        ],
        &["x", "y"],
    );
    assert_eq!(answer(&cg, "u/u.go", "use", "M"), DEFERRED);
}

#[test]
fn repair_r5_field_of_defined_type_hides_deeper_method() {
    let v = format!(
        "package v\n\nimport \"example/q\"\n\n{PARTIAL_INTERFACE}\n{BASE}\n\
        type W struct{{ q.G; In }}\ntype In struct{{ Base; Outer }}\n"
    );
    let cg = tagged_program(
        &[
            ("v/v.go", &v),
            ("u/u.go", PARTIAL_CALL),
            (
                "q/q.go",
                "package q\n\ntype G F\ntype F struct{ M func() }\n",
            ),
            MID_X,
            MID_Y,
            NAMESAKE_W,
        ],
        &["x", "y"],
    );
    assert_eq!(answer(&cg, "u/u.go", "use", "M"), DEFERRED);
}

#[test]
fn repair_r6_interface_hides_deeper_method_in_one_build() {
    let v = format!(
        "package v\n\n{PARTIAL_INTERFACE}\n{BASE}\n\
        type W struct{{ Outer; In }}\ntype In struct{{ Base }}\n"
    );
    let cg = tagged_program(
        &[
            ("v/v.go", &v),
            ("u/u.go", PARTIAL_CALL),
            MID_X,
            (
                "v/mid_y.go",
                "//go:build y && !x\n\npackage v\n\ntype Mid interface{ Leaf; M() }\n",
            ),
            NAMESAKE_W,
        ],
        &["x", "y"],
    );
    assert_eq!(answer(&cg, "u/u.go", "use", "M"), NO_SELECTOR);
}

#[test]
fn repair_r7_method_beside_partial_interface_in_one_build() {
    let v = format!(
        "package v\n\n{PARTIAL_INTERFACE}\n\
        type Base struct{{}}\ntype W struct{{ Outer; Base }}\n"
    );
    let caller = PARTIAL_CALL.replace("x || y", "x");
    let cg = tagged_program(
        &[
            ("v/v.go", &v),
            ("u/u.go", &caller),
            (
                "v/base_x.go",
                "//go:build x\n\npackage v\n\nfunc (Base) M() {}\n",
            ),
            MID_X,
            MID_Y,
            NAMESAKE_W,
        ],
        &["x", "y"],
    );
    assert_eq!(answer(&cg, "u/u.go", "use", "M"), DEFERRED);
}

#[test]
fn repair_r8_known_limit_method_below_partial_interface() {
    let cg = partial_interface_program("type W struct{ Outer; In }\ntype In struct{ Base }");
    assert_eq!(answer(&cg, "u/u.go", "use", "M"), DEFERRED);
}

#[test]
fn repair_r9_interface_wins_on_an_embedded_field_of_a_parameter() {
    let a = "package a\n\nimport \"example/q\"\n\ntype Leaf struct{}\nfunc (Leaf) M() {}\ntype In struct{ Leaf }\ntype B struct{ In; q.I }\ntype S struct{ *B }\nfunc use(s S) { s.B.M() }\n";
    let cg = program(&[
        ("a/a.go", a),
        ("q/q.go", "package q\n\ntype I interface{ M() }\n"),
        Z,
    ]);
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), "drop ExternalReceiver");
}
