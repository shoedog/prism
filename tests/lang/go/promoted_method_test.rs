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
    let a = format!(
        "{}\nfunc entry() {{ s := N{{I: Leaf{{}}}}; use(s); s.Own() }}\n",
        leaf_below("q.I", "M")
    );
    let q = "package q\n\ntype I interface{ M() }\n";
    let cg = program(&[("a/a.go", &a), ("q/q.go", q), Z]);
    // A parameter keeps the possible target; the method's own receiver has both implementers of `q.I`.
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), "a/a.go:7 nameonly");
    let implementers = "a/a.go:7 exact, z/z.go:5 exact";
    assert_eq!(answer(&cg, "a/a.go", "Own", "M"), implementers);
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
fn limit_embedded_interface_below_the_method() {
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

/// A varying selector has no single body. The other selector is stable in every build.
#[test]
fn stable_selector_beside_build_tagged_methods() {
    let a = "package a\ntype Leaf struct{}\nfunc (Leaf) Same() {}\ntype S struct{ Leaf }\ntype Wrapper struct{ S }\nfunc (s S) Own() { s.Same() }\n";
    let callers =
        "package a\nfunc written(s S) { s.Same() }\nfunc field(s Wrapper) { s.S.Same() }\n";
    let x = "//go:build x\n\npackage a\n\nfunc (Leaf) M() {}\n";
    let nx = "//go:build !x\n\npackage a\n\nfunc (Leaf) M() {}\n";
    let mut sources = vec![("a/a.go", a), ("a/a_test.go", callers), ("a/x.go", x), Z];
    let optional = tagged_program(&sources, &["", "x"]);
    assert_receiver_routes(&optional, "Same", "a/a.go:3");

    let a = a.replace("s.Same()", "s.Same(); s.M()");
    let callers = callers
        .replace("Same()", "Same(); s.M()")
        .replace("s.S.Same(); s.M()", "s.S.Same(); s.S.M()");
    sources[0].1 = &a;
    sources[1].1 = &callers;
    sources.push(("a/nx.go", nx));
    let split = tagged_program(&sources, &["", "x"]);
    assert_receiver_routes(&split, "Same", "a/a.go:3");
    for (file, caller) in [
        ("a/a.go", "Own"),
        ("a/a_test.go", "written"),
        ("a/a_test.go", "field"),
    ] {
        assert_eq!(
            answer(&split, file, caller, "M"),
            "a/nx.go:5 nameonly, a/x.go:5 nameonly"
        );
    }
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
    let a = "package a\n\nimport \"example/q\"\n\ntype Leaf struct{}\nfunc (Leaf) M() {}\ntype In struct{ Leaf }\ntype B struct{ In; q.I }\ntype S struct{ *B }\nfunc use(s S) { s.B.M() }\nfunc entry() { use(S{&B{I: Leaf{}}}) }\n";
    let cg = program(&[
        ("a/a.go", a),
        ("q/q.go", "package q\n\ntype I interface{ M() }\n"),
        Z,
    ]);
    let manifest = prism::navigation::queries::interface_dispatch_manifest(&cg);
    let rows = manifest["sites"].as_array().expect("manifest sites");
    let row = rows
        .iter()
        .find(|row| row["line"] == 10 && row["method"] == "M")
        .expect("field site");
    assert_eq!(row["dispatch_route"], "field_proof");
    assert_eq!(row["fanout"], 1);
    assert_eq!(answer(&cg, "a/a.go", "use", "M"), "a/a.go:6 nameonly");
}

fn assert_receiver_routes(cg: &CallGraph, method: &str, target: &str) {
    for (file, caller) in [
        ("a/a_test.go", "written"),
        ("a/a_test.go", "field"),
        ("a/a.go", "Own"),
    ] {
        assert_eq!(
            answer(cg, file, caller, method),
            format!("{target} exact"),
            "{caller}.{method}"
        );
    }
}

fn strategy_routes(strategy: &str, status: &str) {
    let a = format!(
        "package a\nimport \"example/rest\"\nimport \"example/names\"\n\
         type {strategy} struct {{ rest.DeclarativeValidation; names.NameGenerator }}\n\
         func (*{strategy}) Canonicalize(any) {{}}\n\
         type {status} struct {{ *{strategy} }}\n\
         type Wrapper struct {{ *{status} }}\n\
         func (s *{status}) Own() {{ s.Canonicalize(nil) }}\n"
    );
    let test = format!(
        "package a\nfunc written(s *{status}) {{ s.Canonicalize(nil) }}\n\
         func field(w Wrapper) {{ w.{status}.Canonicalize(nil) }}\n"
    );
    let cg = tagged_program(&[
        ("a/a.go", &a), ("a/a_test.go", &test),
        ("rest/rest.go", "package rest\nimport \"example/runtime\"\ntype DeclarativeValidation struct{ *runtime.Scheme }\n"),
        ("names/names.go", "package names\ntype NameGenerator interface { GenerateName(string) string }\n"),
        ("runtime/scheme.go", "package runtime\ntype Scheme struct{}\n"),
        ("runtime/model.go", "//go:build !ignore_autogenerated\n\npackage runtime\nfunc (Scheme) OpenAPIModelName() string { return \"\" }\n"),
    ], &["", "ignore_autogenerated"]);
    assert_receiver_routes(&cg, "Canonicalize", "a/a.go:5");
}

#[test]
fn kubernetes_resourceclaim_status_strategy() {
    strategy_routes("resourceclaimStrategy", "resourceclaimStatusStrategy");
}

#[test]
fn kubernetes_podgroup_status_strategy() {
    strategy_routes("podGroupStrategy", "podGroupStatusStrategy");
}

#[test]
fn kubernetes_fake_volume_hosts() {
    let a = "package a
import . \"example/volume\"
type fakeVolumeHost struct{ pluginMgr *VolumePluginMgr }
func (f *fakeVolumeHost) GetPluginMgr() *VolumePluginMgr { return f.pluginMgr }
func (*fakeVolumeHost) GetPodsDir() string { return \"\" }
func (*fakeVolumeHost) WaitForKubeletErrNil() error { return nil }
type fakeKubeletVolumeHost struct{ fakeVolumeHost }
type fakeAttachDetachVolumeHost struct{ fakeVolumeHost }
type Wrapper struct{ *fakeKubeletVolumeHost }
func (s *fakeAttachDetachVolumeHost) Own() { s.GetPluginMgr(); s.GetPodsDir(); s.WaitForKubeletErrNil() }
";
    let cg = program(&[
        ("a/a.go", a),
        ("a/a_test.go", "package a\nfunc written(s *fakeKubeletVolumeHost) { s.GetPluginMgr(); s.GetPodsDir(); s.WaitForKubeletErrNil() }\nfunc field(w Wrapper) { w.fakeKubeletVolumeHost.GetPluginMgr(); w.fakeKubeletVolumeHost.GetPodsDir(); w.fakeKubeletVolumeHost.WaitForKubeletErrNil() }\n"),
        ("volume/volume.go", "package volume\ntype VolumePluginMgr struct{}\n"),
    ]);
    for (method, target) in [
        ("GetPluginMgr", "a/a.go:4"),
        ("GetPodsDir", "a/a.go:5"),
        ("WaitForKubeletErrNil", "a/a.go:6"),
    ] {
        assert_receiver_routes(&cg, method, target);
    }
}

#[test]
fn kubernetes_timing_ratio_histogram() {
    let cg = program(&[
        ("a/a.go", "package a\nimport (\"sync\"; \"example/b\")\ntype TimingRatioHistogram struct{ b.Registerable; timingRatioHistogramInner }\ntype timingRatioHistogramInner struct{ sync.Mutex }\nfunc (*timingRatioHistogramInner) Set(float64) {}\ntype Wrapper struct{ *TimingRatioHistogram }\nfunc (s *TimingRatioHistogram) Own() { s.Set(1) }\n"),
        ("a/a_test.go", "package a\nfunc written(s *TimingRatioHistogram) { s.Set(1) }\nfunc field(w Wrapper) { w.TimingRatioHistogram.Set(1) }\n"),
        ("b/b.go", "package b\nimport \"io\"\ntype Registerable interface{ io.Reader; FQName() string }\n"),
    ]);
    assert_receiver_routes(&cg, "Set", "a/a.go:5");
}

#[test]
fn own_receiver_in_test_beside_namesake_keeps_test_method() {
    let cg = program(&[
        ("a/a.go", "package a\nimport \"example/c\"\ntype Mid struct{}\ntype W struct{ *c.Actual }\ntype P struct{ Mid; W }\n"),
        ("a/a_test.go", "package a\nfunc (Mid) Len() int { return 0 }\nfunc (p P) own() int { return p.Len() }\n"),
        ("c/c.go", "package c\ntype Actual struct{}\nfunc (*Actual) Len() int { return 1 }\n"),
        ("b/b.go", "package b\ntype P int\n"),
    ]);
    assert_eq!(
        answer(&cg, "a/a_test.go", "own", "Len"),
        "a/a_test.go:2 nameonly"
    );
}

#[test]
fn limit_ordinary_caller_uses_its_own_file_build() {
    let a = HOOKED_A.replace(
        "func use(s S) { s.M() }",
        "func use(s S) int { return s.M() }",
    );
    let cg = program(&[
        ("a/a.go", &a),
        ("a/a_test.go", "package a\nimport \"testing\"\nfunc (Hook) M() int { return 2 }\nfunc TestTarget(t *testing.T) { if use(S{}) != 2 { t.Fatal(\"test build must select Hook.M\") } }\n"),
        ("q/q.go", "package q\ntype D struct{}\nfunc (*D) M() int { return 1 }\n"),
        Z,
    ]);
    assert_promoted(&cg, "a/a.go", "use", "M", "q/q.go:3");
}

#[test]
fn limit_test_method_on_a_function_result() {
    let a = format!("{HOOKED_A}\nfunc makeS() S {{ return S{{}} }}\n");
    let cg = program(&[
        ("a/a.go", &a),
        (
            "a/a_test.go",
            "package a\nfunc (Hook) M() {}\nfunc internal() { makeS().M() }\n",
        ),
        Q,
        Z,
    ]);
    assert_eq!(
        answer(&cg, "a/a_test.go", "internal", "M"),
        "a/a_test.go:2 nameonly"
    );
}

#[test]
fn test_constructor_beside_namesake_promotes_test_methods() {
    let a = (
        "a/client_test.go",
        "package a_test\ntype client struct{ framer }\nfunc newClient() *client { return &client{} }\nfunc use() { c := newClient(); c.wantIdle(); c.wantFrame() }\n",
    );
    let framer = (
        "a/framer_test.go",
        "package a_test\ntype framer struct{}\nfunc (*framer) wantIdle() {}\nfunc (*framer) wantFrame() {}\n",
    );
    let b = (
        "b/client_test.go",
        "package b\ntype client struct{ *conn }\ntype conn struct{}\nfunc (*conn) wantFrame() {}\nfunc newClient() *client { return &client{conn: &conn{}} }\nfunc use() { c := newClient(); c.wantFrame() }\n",
    );
    let alone = program(&[a, framer]);
    assert_promoted(&alone, a.0, "use", "wantIdle", "a/framer_test.go:3");

    let both = program(&[a, framer, b]);
    let owner = prism::resolution::GoOwnerIdentity {
        package_dir: "a".into(),
        package_clause: "a_test".into(),
        name: "client".into(),
    };
    assert!(
        both.go_promoted_selector_snapshot().owners[&owner].declarations[0]
            .promoted_methods
            .iter()
            .any(|method| method.method == "wantIdle" && method.target.file == framer.0)
    );
    assert_promoted(&both, a.0, "use", "wantIdle", "a/framer_test.go:3");
    assert_promoted(&both, a.0, "use", "wantFrame", "a/framer_test.go:4");
    assert_promoted(&both, b.0, "use", "wantFrame", "b/client_test.go:4");
}

#[test]
fn promotion_past_equal_or_deeper_unknown_embeds() {
    for (types, embeds) in [
        (
            "type Original struct{}\ntype Defined Original",
            "Leaf; Defined",
        ),
        ("type Generic[T any] struct{}", "Leaf; Generic[int]"),
        ("", "*S; Leaf"),
        ("import \"io\"", "Leaf; io.Reader"),
    ] {
        let a = format!(
            "package a\n{types}\ntype S struct{{ {embeds} }}\n\
             type Leaf struct{{}}\nfunc (Leaf) M() {{}}\n\
             type Wrapper struct{{ S }}\nfunc (s S) Own() {{ s.M() }}\n"
        );
        let cg = program(&[
            ("a/a.go", &a),
            (
                "a/a_test.go",
                "package a\nfunc written(s S) { s.M() }\nfunc field(s Wrapper) { s.S.M() }\n",
            ),
            Z,
        ]);
        let line = a
            .lines()
            .position(|line| line.starts_with("func (Leaf)"))
            .unwrap()
            + 1;
        assert_receiver_routes(&cg, "M", &format!("a/a.go:{line}"));
    }
}

fn mixed_embed_kind(without_x: &str, with_x: &str, embeds: &str) -> CallGraph {
    let a = format!(
        "package a\nimport (\"example/q\"; \"example/r\")\n\
         type Deep struct{{ r.Leaf }}\ntype Mid struct{{ Deep }}\ntype Lower struct{{ q.Hook }}\n\
         type S struct{{ {embeds} }}\ntype W struct{{ S }}\n\
         func written(s S) int {{ return s.M() }}\n\
         func field(w W) int {{ return w.S.M() }}\n\
         func (s S) Own() int {{ return s.M() }}\n"
    );
    let without_x = format!("//go:build !x\n\npackage q\n{without_x}\n");
    let with_x = format!("//go:build x\n\npackage q\n{with_x}\n");
    tagged_program(
        &[
            ("a/a.go", &a),
            ("q/off.go", &without_x),
            ("q/on.go", &with_x),
            (
                "r/r.go",
                "package r\ntype Leaf struct{}\nfunc (Leaf) M() int { return 1 }\n",
            ),
            Z,
        ],
        &["", "x"],
    )
}

#[test]
fn mixed_embed_kind_does_not_back_a_new_exact() {
    let mut wrong = Vec::new();
    for (name, without_x, with_x) in [
        ("function", "type Hook struct{}", "type Hook func()\nfunc (Hook) M() int { return 2 }"),
        ("literal interface", "type Hook interface{}", "type Hook func()\nfunc (Hook) M() int { return 2 }"),
        ("defined interface", "type Hook struct{}", "type I interface { M() int }\ntype Hook I"),
        ("defined struct with a function field", "type Hook struct{}", "type Base struct { M func() int }\ntype Hook Base"),
        ("defined struct with a promoted method", "type Hook struct{}", "type Base struct { Near }\ntype Hook Base\ntype Near struct{}\nfunc (Near) M() int { return 2 }"),
        ("two structs", "type Hook struct{}", "type Hook struct{}\nfunc (Hook) M() int { return 2 }"),
        ("two non-structs", "type Hook int", "type Hook func()\nfunc (Hook) M() int { return 2 }"),
    ] {
        let cg = mixed_embed_kind(without_x, with_x, "Mid; q.Hook");
        for caller in ["written", "field", "Own"] {
            let answer = answer(&cg, "a/a.go", caller, "M");
            if answer.contains(" exact") {
                wrong.push(format!("{name}, {caller}: {answer}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "unexpected Exact targets:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn mixed_embed_kind_keeps_exact_for_other_selectors_and_deeper_embeds() {
    for (with_x, embeds, target) in [
        (
            "type Hook func()\nfunc (Hook) N() {}",
            "Mid; q.Hook",
            "r/r.go:3",
        ),
        (
            "type Hook func()\nfunc (Hook) M() int { return 2 }",
            "r.Leaf; Lower",
            "r/r.go:3",
        ),
    ] {
        let cg = mixed_embed_kind("type Hook struct{}", with_x, embeds);
        for caller in ["written", "field", "Own"] {
            assert_promoted(&cg, "a/a.go", caller, "M", target);
        }
    }
}

/// Known limit: the names of a type defined by another named type are not read, so the type is a
/// doubt for every method behind it, here for `M` although `Base` only has `N`.
#[test]
fn mixed_embed_kind_defined_by_a_named_type_withholds() {
    let with_x = "type Base struct { N func() int }\ntype Hook Base";
    let cg = mixed_embed_kind("type Hook struct{}", with_x, "Mid; q.Hook");
    for caller in ["written", "field", "Own"] {
        let answer = answer(&cg, "a/a.go", caller, "M");
        assert!(!answer.contains(" exact"), "{caller}: {answer}");
    }
}
