//! The method receiver as the base of a field chain, `s.repo.Find()` (#1088, slice 4b).
//!
//! RED rows fail without the rule; a test named `control_` passes there too and must stay.

use super::route_review_tests::diff;
use super::route_tests::edges;
use super::tests::{load_graph, write_files};
use crate::api::{build_context, load_review_inputs, ReviewOptions};
use crate::call_graph::{CallGraph, CallSite};
use crate::resolution::ResolutionConfidence;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_receiver_base")
}

/// The table rows of one mark, each `file:line call: outcome`, and the same rows as the graph
/// answers them. Table and sites are both in source order.
fn table(mark: &str) -> (Vec<String>, Vec<String>) {
    let cg = load_graph(&fixture().join("m1d"));
    let text = std::fs::read_to_string(fixture().join("EXPECTED.tsv")).unwrap();
    let rows: Vec<Vec<&str>> = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split('\t').collect())
        .collect();
    let files: BTreeSet<&str> = rows.iter().map(|row| row[0]).collect();
    let mut sites: Vec<_> = cg.calls.values().flatten().collect();
    sites.retain(|site| files.contains(site.caller.file.as_str()));
    sites.sort_by_key(|site| (&site.caller.file, site.start_byte, site.end_byte));
    assert_eq!(sites.len(), rows.len(), "one table row per call site");
    let (mut expected, mut actual) = (Vec::new(), Vec::new());
    for (row, site) in rows.iter().zip(sites) {
        assert_eq!(row[1], site.line.to_string(), "{row:?}");
        if row[3] != mark {
            continue;
        }
        let key = format!("{}:{} {}", row[0], row[1], row[2]);
        expected.push(format!("{key}: {}", row[4]));
        actual.push(format!("{key}: {}", outcome_of(&cg, site)));
    }
    (expected, actual)
}

/// Every target of the call with its grade and kind, or why it has none.
fn outcome_of(cg: &CallGraph, site: &CallSite) -> String {
    let outcome = cg.resolve_call_site_full(site);
    let mut targets: Vec<(String, String)> = outcome
        .resolved
        .iter()
        .map(|r| {
            let grade = match r.confidence {
                ResolutionConfidence::Exact => "exact",
                ResolutionConfidence::NameOnly => "name_only",
            };
            let target = format!("{}:{}", r.target.file, r.target.start_line);
            (format!("{grade}/{}", r.kind.as_str()), target)
        })
        .collect();
    targets.sort();
    match outcome.drop.filter(|_| targets.is_empty()) {
        Some(drop) => format!("drop {drop:?}"),
        None => {
            let edges: Vec<_> = targets.iter().map(|(g, t)| format!("{g} {t}")).collect();
            edges.join(";")
        }
    }
}

#[test]
fn a_field_chain_on_the_receiver_has_the_declared_type_of_the_field() {
    let (expected, actual) = table("RED");
    assert_eq!(expected.len(), 36);
    assert_eq!(actual, expected);
}

/// Shadowed receivers, promoted fields, aliases, fields of a type parameter, types declared
/// per platform and everything else that is no field chain on the receiver.
#[test]
fn control_every_other_call_keeps_its_outcome() {
    let (expected, actual) = table("STAY");
    assert_eq!(actual, expected);
}

/// The elements of a written slice or map, each also with the method of another type in its file.
#[test]
fn a_field_chain_on_an_element_has_the_concrete_type() {
    let (expected, actual) = table("ELEMENT-RED");
    assert_eq!(expected.len(), 3);
    assert_eq!(actual, expected);
}

/// A field with a type of its own in a generic struct.
#[test]
fn rb23_field_of_a_generic_receiver_has_its_written_type() {
    let (expected, actual) = table("GENERIC-RED");
    assert_eq!(expected.len(), 1);
    assert_eq!(actual, expected);
}

/// The method of an interface that the struct of the field embeds.
#[test]
fn an_interface_embedded_by_the_type_of_the_field() {
    let (expected, actual) = table("EMBED-RED");
    assert_eq!(expected.len(), 1);
    assert_eq!(actual, expected);
    let interface = "package app

type I interface{ M() }

type H struct{ I }

type S struct{ h H }

func (s *S) F() { s.h.M() }
";
    let every = [
        "lib/lib.go:5",
        "lib/lib.go:9",
        "q/q.go:11",
        "q/q.go:5",
        "w/w.go:5",
    ];
    let every = every.map(|target| format!("exact/interface_dispatch {target}"));
    let found = said(
        &program(&[("app/app.go", interface)], None),
        "app/app.go",
        "s.h.M",
    );
    assert_eq!(found, every.join(";"));
}

/// A field of the name of a type switch, in two clauses of one type each (#1257). The call after
/// the switch has the same spelling and the receiver.
#[test]
fn rb13_a_field_of_a_clause_variable_has_the_type_of_its_clause() {
    let (expected, actual) = table("CLAUSE-RED");
    assert_eq!(expected.len(), 2);
    assert_eq!(actual, expected);
}

/// Three written fields, which the last reader follows (`element_value.rs`, #1257).
#[test]
fn rb25_a_chain_of_three_fields_has_the_type_of_the_last() {
    let (expected, actual) = table("HOPS-RED");
    assert_eq!(expected.len(), 1);
    assert_eq!(actual, expected);
}

#[test]
fn rb27_method_result_has_the_declared_pointer_type() {
    let (expected, actual) = table("METHOD-RED");
    assert_eq!(expected.len(), 1);
    assert_eq!(actual, expected);
}

// ---- Shapes the fixture does not hold: two types in the repository have `M`. ----

const GO_MOD: (&str, &str) = ("go.mod", "module example.test/r\n\ngo 1.22\n");
const LIB: (&str, &str) = (
    "lib/lib.go",
    "package lib

type A struct{}

func (a *A) M() {}

type B struct{}

func (b *B) M() {}

type Base struct{ T *A }

type AA = A
",
);
const A_M: &str = "lib/lib.go:5 exact";

fn graph(files: &[(&str, &str)]) -> CallGraph {
    let temp = tempfile::tempdir().unwrap();
    write_files(temp.path(), &[GO_MOD, LIB]);
    write_files(temp.path(), files);
    load_graph(temp.path())
}

fn exact(edges: &[String]) -> Vec<&String> {
    edges.iter().filter(|e| e.ends_with(" exact")).collect()
}

const USE: &str = "package app

func (s *Svc) Run() { s.t.M() }
";

fn svc(build: &str, field: &str) -> String {
    format!("{build}package app\n\nimport \"example.test/r/lib\"\n\ntype Svc struct{{ {field} }}\n")
}

#[test]
fn a_struct_of_another_file_of_the_package_gives_the_field_its_type() {
    let cg = graph(&[("app/use.go", USE), ("app/svc.go", &svc("", "t *lib.A"))]);
    assert_eq!(edges(&cg, "app/use.go", "s.t.M"), [A_M]);
}

/// Each build compiles one of the two structs, and the field has another type in each.
#[test]
fn control_a_struct_declared_once_per_build_gives_no_exact_edge() {
    let cg = graph(&[
        ("app/use.go", USE),
        ("app/svc_linux.go", &svc("", "t *lib.A")),
        (
            "app/svc_other.go",
            &svc("//go:build !linux\n\n", "t *lib.B"),
        ),
    ]);
    let found = edges(&cg, "app/use.go", "s.t.M");
    assert!(exact(&found).is_empty(), "{found:?}");
}

/// The interface of the field has another method set per build.
#[test]
fn control_an_interface_declared_once_per_build_gives_no_exact_edge() {
    let api = |build: &str, set: &str| {
        format!("{build}package app\n\ntype api interface{{ {set} }}\n\ntype one struct{{}}\n\nfunc (o one) M() {{}}\n")
    };
    let cg = graph(&[
        ("app/use.go", USE),
        ("app/svc.go", "package app\n\ntype Svc struct{ t api }\n"),
        ("app/api_linux.go", &api("", "M()")),
        (
            "app/api_other.go",
            &api("//go:build !linux\n\n", "M(); N()"),
        ),
    ]);
    let found = edges(&cg, "app/use.go", "s.t.M");
    assert!(exact(&found).is_empty(), "{found:?}");
}

/// An empty satisfier set keeps the name-only fallback and its prerequisite counter.
#[test]
fn an_interface_field_withholds_an_empty_set() {
    for (done, expected, withheld) in [
        ("error", "app/svc.go:10 exact", None),
        ("<-chan struct{ n int }", "app/svc.go:10 nameonly", Some(&1)),
    ] {
        let types = format!(
            "package app\n\ntype api interface {{\n\tOnly()\n\tDone() {done}\n}}\n\ntype one struct{{}}\n\nfunc (o one) Only() {{}}\n\nfunc (o one) Done() {done} {{ return nil }}\n\ntype Svc struct{{ t api }}\n"
        );
        let cg = graph(&[
            (
                "app/use.go",
                "package app\n\nfunc (s *Svc) Run() { s.t.Only() }\n",
            ),
            ("app/svc.go", &types),
        ]);
        let found = edges(&cg, "app/use.go", "s.t.Only");
        assert_eq!(found, [expected], "{done}");
        let drops = &cg.go_receiver_prereq_drops;
        assert_eq!(drops.get("receiver_base_interface"), withheld, "{drops:?}");
    }
}

#[test]
fn an_interface_field_withholds_a_set_that_rejects_the_recorded_arity() {
    let cg = graph(&[(
        "app/app.go",
        "\
package app
type I interface{ Sum(int, int) }
type Svc struct{ t I }
type One struct{}
func (One) Sum(int, int) {}
func pair() (int, int) { return 0, 0 }
func (s Svc) Run() { s.t.Sum(0, 0); s.t.Sum(pair()) }
",
    )]);
    let mut sites: Vec<_> = cg
        .calls
        .values()
        .flatten()
        .filter(|site| site.callee_name == "Sum")
        .collect();
    sites.sort_by_key(|site| site.start_byte);
    let [direct, tuple] = sites.as_slice() else {
        panic!("expected both calls to Sum");
    };
    assert!(direct.receiver_owner_identity.is_some());
    assert!(tuple.receiver_owner_identity.is_none());
    assert_eq!(
        cg.go_receiver_prereq_drops.get("receiver_base_interface"),
        Some(&1)
    );
}

/// `M` is declared once per build: the type is known, the method's declaration is not one.
#[test]
fn control_a_method_declared_once_per_build_gives_no_exact_edge() {
    let method = |build: &str| format!("{build}package app\n\nfunc (c *conn) M() {{}}\n");
    let cg = graph(&[
        ("app/use.go", USE),
        (
            "app/svc.go",
            "package app\n\ntype conn struct{}\n\ntype Svc struct{ t *conn }\n",
        ),
        ("app/conn_linux.go", &method("")),
        ("app/conn_other.go", &method("//go:build !linux\n\n")),
    ]);
    let found = edges(&cg, "app/use.go", "s.t.M");
    assert!(exact(&found).is_empty(), "{found:?}");
}

/// `T` is a field of the embedded `lib.Base`: promoted, so the owner's own struct has no such
/// field. The spelled hop through `Base` is one.
#[test]
fn a_field_promoted_from_another_package_is_proved_as_its_spelled_hop_is() {
    let cg = graph(&[(
        "app/use.go",
        "package app

import \"example.test/r/lib\"

type Svc struct{ lib.Base }

func (s *Svc) Promoted() { s.T.M() }

func (s *Svc) Spelled() { s.Base.T.M() }
",
    )]);
    let found = edges(&cg, "app/use.go", "s.T.M");
    assert_eq!(found, [A_M]);
    assert_eq!(edges(&cg, "app/use.go", "s.Base.T.M"), [A_M]);
}

/// An alias as the field's type is another name of the type: no edge to the wrong type.
#[test]
fn control_a_field_of_an_alias_type_has_no_wrong_exact_edge() {
    let cg = graph(&[("app/use.go", USE), ("app/svc.go", &svc("", "t *lib.AA"))]);
    let found = edges(&cg, "app/use.go", "s.t.M");
    assert!(exact(&found).iter().all(|e| *e == A_M), "{found:?}");
}

/// A method value is no call of `M`; the call of the value has no receiver.
/// The field's type is the package's `A`. A type of that name in the function around the call is
/// told apart by no key here: the step is not proved, and the call keeps the answer it had.
#[test]
fn a_type_of_the_name_in_the_function_withholds_the_field() {
    let app = "package app

type A struct{}

func (a *A) M() {}

type S struct{ a *A }

func (s *S) Run() {
	type A struct{}
	s.a.M()
	_ = A{}
}
";
    let cg = graph(&[GO_MOD, ("app/app.go", app)]);
    let drops = &cg.go_receiver_prereq_drops;
    assert_eq!(drops.get("receiver_base_local_type"), Some(&1), "{drops:?}");
    assert_eq!(edges(&cg, "app/app.go", "s.a.M"), ["app/app.go:5 nameonly"]);
}

#[test]
fn control_a_method_value_is_no_call() {
    let cg = graph(&[
        ("app/svc.go", &svc("", "t *lib.A")),
        (
            "app/use.go",
            "package app\n\nfunc (s *Svc) Run() {\n\tf := s.t.M\n\tf()\n}\n",
        ),
    ]);
    let names: Vec<&str> = cg
        .calls
        .values()
        .flatten()
        .filter(|site| site.caller.file == "app/use.go")
        .map(|site| site.callee_name.as_str())
        .collect();
    assert_eq!(names, ["f"]);
}

// ---- A review and the cached graph. ----

const FILES: [&str; 3] = ["app/use.go", "app/svc.go", "lib/lib.go"];

fn review(root: &Path, files: &[&str], scoped: bool, cache: Option<&Path>) -> Vec<String> {
    let mut opts = ReviewOptions::new(root);
    opts.scoped_cpg = scoped;
    opts.cache_dir = cache.map(Path::to_path_buf);
    let inputs = load_review_inputs(&opts, &diff(files)).unwrap();
    let built = build_context(&inputs, &opts).unwrap();
    edges(&built.ctx.cpg.call_graph, FILES[0], "s.t.M")
}

/// A sibling the diff does not name declares the struct, the method or the type of the field
/// again for another build.
/// A review that did not load it is as unsure as a full load.
#[test]
fn a_review_is_no_surer_than_a_full_load() {
    const NOT_LINUX: &str = "//go:build !linux\n\n";
    let method = |build: &str| format!("{build}package app\n\nfunc (c *conn) M() {{}}\n");
    let types = "package app\n\ntype conn struct{}\n\ntype Svc struct{ t *conn }\n";
    let field = "package app\n\ntype Svc struct{ t *conn }\n";
    let send = |name: &str| format!("\ntype {name} struct{{}}\n\nfunc (c *{name}) M() {{}}\n");
    let conn = |build: &str, is: &str| format!("{build}package app\n\ntype conn {is}\n");
    let twice = [
        vec![
            (FILES[1], svc(NOT_LINUX, "t *lib.A")),
            ("app/svc_linux.go", svc("", "t *lib.B")),
        ],
        vec![
            (FILES[1], format!("{}\nfunc (c *conn) M() {{}}\n", types)),
            ("app/other.go", "package app\n".to_string()),
        ],
        vec![
            ("app/conn_other.go", method(NOT_LINUX)),
            ("app/conn_linux.go", method("")),
        ],
        vec![
            ("app/conn_other.go", conn(NOT_LINUX, "= win")),
            ("app/conn_linux.go", conn("", "= unix")),
            (FILES[1], format!("{field}{}{}", send("win"), send("unix"))),
        ],
        vec![
            ("app/conn_other.go", conn(NOT_LINUX, "struct{ a int }")),
            ("app/conn_linux.go", conn("", "struct{ b int }")),
            (FILES[1], format!("{field}\nfunc (c *conn) M() {{}}\n")),
        ],
        // An alias between the field's type and the struct.
        vec![
            (
                "app/conn_other.go",
                conn(NOT_LINUX, "= win").replace("conn", "mid"),
            ),
            (
                "app/conn_linux.go",
                conn("", "= unix").replace("conn", "mid"),
            ),
            (
                FILES[1],
                format!("{field}\ntype conn = mid\n{}{}", send("win"), send("unix")),
            ),
        ],
        vec![
            ("app/conn_other.go", conn(NOT_LINUX, "interface{ M() }")),
            ("app/conn_linux.go", conn("", "interface{ M(); N() }")),
            (FILES[1], format!("package app\ntype Svc struct{{ t conn }}\n{}", send("win"))),
        ],
        vec![
            ("app/conn_other.go", conn(NOT_LINUX, "= api").replace("conn", "mid")),
            ("app/conn_linux.go", conn("", "= other").replace("conn", "mid")),
            (FILES[1], format!("package app\ntype Svc struct{{ t conn }}\ntype conn mid\ntype api interface{{ M() }}\ntype other interface{{ M(); N() }}\n{}", send("win"))),
        ],
    ];
    let mut wrong = Vec::new();
    for (row, files) in twice.iter().enumerate() {
        let temp = tempfile::tempdir().unwrap();
        write_files(
            temp.path(),
            &[GO_MOD, LIB, (FILES[0], USE), (FILES[1], types)],
        );
        let texts: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, &**t)).collect();
        write_files(temp.path(), &texts);
        let diff_files = [FILES[0], FILES[1], FILES[2], files[0].0];
        let changed: BTreeSet<&str> = diff_files.into_iter().collect();
        let changed: Vec<&str> = changed.into_iter().collect();
        let full = load_graph(temp.path());
        let full = exact(&edges(&full, FILES[0], "s.t.M")).len();
        for scoped in [false, true] {
            let found = review(temp.path(), &changed, scoped, None);
            if exact(&found).len() != full {
                wrong.push(format!(
                    "{row} scoped={scoped}: {found:?}, full load {full}"
                ));
            }
        }
        assert_eq!(full, usize::from(row == 1), "{row}");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The caller's file never changes; a partial cache hit answers as a cold build.
#[test]
fn a_partial_hit_reads_the_field_as_a_cold_build() {
    let temp = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write_files(temp.path(), &[GO_MOD, LIB, (FILES[0], USE)]);
    let lib = LIB.1;
    let split = lib.replace("func (a *A) M() {}\n", "");
    let platform = "package lib\n\nfunc (a *A) M() {}\n";
    let other = "//go:build !linux\n\npackage lib\n\nfunc (a *A) M() {}\n";
    let files = [
        "app/use.go",
        "app/svc.go",
        "lib/lib.go",
        "lib/m_linux.go",
        "lib/m_other.go",
    ];
    let steps: [(&str, String, &str, &str, &[&str]); 5] = [
        ("start", svc("", "t *lib.A"), lib, "package lib\n", &[A_M]),
        (
            "field type",
            svc("", "t *lib.B"),
            lib,
            "package lib\n",
            &["lib/lib.go:9 exact"],
        ),
        ("back", svc("", "t *lib.A"), lib, "package lib\n", &[A_M]),
        (
            "method per build",
            svc("", "t *lib.A"),
            &split,
            platform,
            &[],
        ),
        (
            "back again",
            svc("", "t *lib.A"),
            lib,
            "package lib\n",
            &[A_M],
        ),
    ];
    for (step, struct_file, lib_file, linux, expected) in steps {
        let rest = if linux == platform {
            other
        } else {
            "package lib\n"
        };
        write_files(
            temp.path(),
            &[
                (files[1], &struct_file),
                (files[2], lib_file),
                (files[3], linux),
                (files[4], rest),
            ],
        );
        for scoped in [false, true] {
            let cold = review(temp.path(), &files, scoped, None);
            assert_eq!(exact(&cold), expected, "{step}, cold, scoped={scoped}");
        }
        let cold = review(temp.path(), &files, false, None);
        for pass in ["partial hit", "hit"] {
            let warm = review(temp.path(), &files, false, Some(cache.path()));
            assert_eq!(warm, cold, "{step}, {pass}");
        }
    }
}

// ---- A promoted method on a field of the method's own receiver (#1257). ----

/// `q.D` has `M` (line 5) and `Same` (line 7); `q.E` has `M` (line 11).
const Q: (&str, &str) = (
    "q/q.go",
    "package q

type D struct{}

func (*D) M() {}

func (*D) Same() {}

type E struct{}

func (*E) M() {}
",
);
/// A type that has nothing to do with the others and has `M`.
const W: (&str, &str) = (
    "w/w.go",
    "package w\n\ntype W struct{}\n\nfunc (*W) M() {}\n",
);
const Q_M: &str = "exact/embedded_promotion q/q.go:5";
const HQ: &str = "type H struct{ *q.D }\n\ntype S struct{ h H }\n\n";
const CALL: &str = "func (s *S) F() { s.h.M() }\n";
const AMBIGUOUS: &str = "drop MultiOwnerCollision";
/// The answer of before, with the type withheld for the method.
const METHOD: &str = "drop MultiOwnerCollision [receiver_base_method]";

fn app(body: &str) -> String {
    format!("package app\n\nimport \"example.test/r/q\"\n\n{body}")
}

/// Run `go vet` over a program when `PRISM_GO_VET` is set.
fn vet(root: &Path) {
    if std::env::var_os("PRISM_GO_VET").is_some() {
        let output = std::process::Command::new("go")
            .args(["vet", "./..."])
            .current_dir(root)
            .output()
            .expect("run go vet");
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{said}");
    }
}

/// The graph of a program that compiles, without the file `missing` when one is named.
fn program(files: &[(&str, &str)], missing: Option<&str>) -> CallGraph {
    let temp = tempfile::tempdir().unwrap();
    write_files(temp.path(), &[GO_MOD, LIB, Q, W]);
    write_files(temp.path(), files);
    vet(temp.path());
    let mut repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    if let Some(missing) = missing {
        repo.files.remove(missing).expect("the file was loaded");
    }
    CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref())
}

/// The call's answer, and the line the rule counted when it withheld the field's type.
fn said(cg: &CallGraph, file: &str, call: &str) -> String {
    let mut sites = cg.calls.values().flatten().filter(|s| {
        s.caller.file == file
            && format!("{}.{}", s.qualifier.as_deref().unwrap_or(""), s.callee_name) == call
    });
    let site = sites
        .next()
        .unwrap_or_else(|| panic!("no site {call} in {file}"));
    assert!(sites.next().is_none(), "two sites {call} in {file}");
    let mut said = outcome_of(cg, site);
    let lines = cg.go_receiver_prereq_drops.keys();
    for line in lines.filter(|line| line.starts_with("receiver_base")) {
        said.push_str(&format!(" [{line}]"));
    }
    said
}

/// One row: the program, the file left out, the call and its expected answer.
struct Row<'a> {
    name: &'a str,
    files: &'a [(&'a str, &'a str)],
    missing: Option<&'a str>,
    file: &'a str,
    call: &'a str,
    expected: &'a str,
}

fn row<'a>(
    name: &'a str,
    files: &'a [(&'a str, &'a str)],
    call: &'a str,
    expected: &'a str,
) -> Row<'a> {
    Row {
        name,
        files,
        missing: None,
        file: "app/app.go",
        call,
        expected,
    }
}

fn check(rows: &[Row<'_>]) {
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|row| {
            let found = said(&program(row.files, row.missing), row.file, row.call);
            (found != row.expected)
                .then(|| format!("{}: {found}, expected {}", row.name, row.expected))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_promoted_method_on_a_field_of_the_receiver_is_certain() {
    let direct = app(&format!("{HQ}{CALL}"));
    let two = app(
        "type H struct{ *q.D }\n\ntype In struct{ h H }\n\ntype S struct{ in In }\n\nfunc (s *S) F() { s.in.h.M() }\n",
    );
    let closure = app(&format!(
        "{HQ}func (s *S) F() {{ func() {{ s.h.M() }}() }}\n"
    ));
    let outside = "package app

import (
\t\"bytes\"

\t\"example.test/r/q\"
)

type H struct {
\tbytes.Buffer
\t*q.D
}

type S struct{ h H }

func (s *S) F() { s.h.M() }
";
    let local = "package app

type base struct{}

func (*base) Same() {}

type K struct{ *base }

type S struct{ k K }

func (s *S) F() { s.k.Same() }
";
    let namesake = app(&format!(
        "{HQ}type W struct{{}}\n\nfunc (*W) M() {{}}\n\n{CALL}"
    ));
    check(&[
        row("direct", &[("app/app.go", &direct)], "s.h.M", Q_M),
        row("two fields", &[("app/app.go", &two)], "s.in.h.M", Q_M),
        row("closure", &[("app/app.go", &closure)], "s.h.M", Q_M),
        row(
            "beside an outside embed",
            &[("app/app.go", outside)],
            "s.h.M",
            Q_M,
        ),
        row(
            "one package",
            &[("app/app.go", local)],
            "s.k.Same",
            "exact/embedded_promotion app/app.go:5",
        ),
        row(
            "a namesake in the file",
            &[("app/app.go", &namesake)],
            "s.h.M",
            Q_M,
        ),
    ]);
}

/// A method filed under a receiver alias can hide a promotion at that depth or below.
#[test]
fn a_method_declared_on_an_alias_of_the_type() {
    let old = "type Old = H\n\nfunc (Old) M() {}\n\nfunc typed(h H) { h.M() }\n";
    let aliased = app(&format!("{HQ}{CALL}\n{old}"));
    let pointer = app(&format!("{HQ}type P = *H\nfunc (P) M() {{}}\n{CALL}"));
    let chain = app(&format!(
        "{HQ}type Old = H\ntype Older = Old\nfunc (Older) M() {{}}\n{CALL}"
    ));
    let shallow = app(
        "type Mid struct{ *q.D }\ntype Old = Mid\nfunc (Old) M() {}\ntype H struct{ Mid }\ntype In struct{ h H }\ntype S struct{ in In }\nfunc (s *S) F() { s.in.h.M() }\n",
    );
    let types = app(HQ);
    let test = "package app\ntype Old = H\nfunc (Old) M() {}\nfunc (s *S) F() { s.h.M() }\n";
    let tagged = "//go:build alt\n\npackage app\ntype Old = H\nfunc (Old) M() {}\n";
    let dot_import = [
        (
            "app/app.go",
            "package app\nimport . \"example.test/r/p\"\nfunc (s *S) F() { s.h.M() }\nfunc typed(h H) { h.M() }\n",
        ),
        (
            "app/s.go",
            "package app\nimport \"example.test/r/p\"\ntype S struct{ h p.H }\n",
        ),
        (
            "p/p.go",
            "package p\nimport \"example.test/r/q\"\ntype H struct{ *q.D }\ntype Old = H\nfunc (Old) M() {}\n",
        ),
    ];
    check(&[
        row(
            "a field",
            &[("app/app.go", &aliased)],
            "s.h.M",
            "name_only/r6_single_owner app/app.go:13 [receiver_base_method]",
        ),
        row(
            "a parameter",
            &[("app/app.go", &aliased)],
            "h.M",
            "drop ConcreteReceiverNoSelector [receiver_base_method]",
        ),
        row(
            "pointer alias",
            &[("app/app.go", &pointer)],
            "s.h.M",
            "name_only/r6_single_owner app/app.go:10 [receiver_base_method]",
        ),
        row(
            "alias chain",
            &[("app/app.go", &chain)],
            "s.h.M",
            "name_only/r6_single_owner app/app.go:11 [receiver_base_method]",
        ),
        row(
            "shallower alias",
            &[("app/app.go", &shallow)],
            "s.in.h.M",
            "name_only/r6_single_owner app/app.go:7 [receiver_base_method]",
        ),
        Row {
            file: "app/app_test.go",
            ..row(
                "test alias method",
                &[("app/app.go", &types), ("app/app_test.go", test)],
                "s.h.M",
                "name_only/r6_single_owner app/app_test.go:3 [receiver_base_method]",
            )
        },
        row(
            "tagged alias method",
            &[
                ("app/app.go", &app(&format!("{HQ}{CALL}"))),
                ("app/alt.go", tagged),
            ],
            "s.h.M",
            METHOD,
        ),
        row(
            "dot-imported parameter type, field",
            &dot_import,
            "s.h.M",
            METHOD,
        ),
        row(
            "dot-imported parameter type, parameter",
            &dot_import,
            "h.M",
            "drop ExternalReceiver [receiver_base_method]",
        ),
    ]);
}

fn no_exact(name: &str, files: &[(&str, &str)], call: &str) {
    let found = said(&program(files, None), "app/app.go", call);
    assert!(!found.starts_with("exact"), "{name}: {call} is {found}");
}

/// The alias of the method stands for `H` in one build, or in both, or by way of such an alias.
#[test]
fn a_method_on_an_alias_without_one_target_withholds_the_promotion() {
    let source = |more: &str| {
        app(&format!(
            "{HQ}type E struct{{}}\n{more}func typed(h H) {{ h.M() }}\n{CALL}"
        ))
    };
    let plain = source("func (Old) M() {}\n");
    let chain = source("type Old = Mid\nfunc (Old) M() {}\n");
    let shallow = app(
        "type Near struct{ *q.D }\ntype H struct{ Near }\ntype E struct{}\ntype S struct{ h H }\nfunc (Old) M() {}\nfunc (s *S) F() { s.h.M() }\n",
    );
    let in_parentheses = source("type Old = (H)\nfunc (Old) M() {}\n");
    let builds = |name: &str, alt: &str, other: &str| {
        (
            format!("//go:build alt\n\npackage app\ntype {name} = {alt}\n"),
            format!("//go:build !alt\n\npackage app\ntype {name} = {other}\n"),
        )
    };
    for (name, source, alias, alt, other) in [
        ("another type in the other build", &plain, "Old", "H", "E"),
        ("the same type in both builds", &plain, "Old", "H", "H"),
        ("a pointer", &plain, "Old", "*H", "*E"),
        ("a chain", &chain, "Mid", "H", "E"),
        ("an embed above the method", &shallow, "Old", "Near", "E"),
        ("parentheses", &in_parentheses, "Unused", "H", "E"),
    ] {
        let (alt, other) = builds(alias, alt, other);
        let files = [
            ("app/app.go", source.as_str()),
            ("app/alt.go", alt.as_str()),
            ("app/other.go", other.as_str()),
        ];
        no_exact(name, &files, "s.h.M");
        if name != "an embed above the method" {
            no_exact(name, &files, "h.M");
        }
    }
    // Another method on such an alias, or one of another package, changes nothing.
    let (alt, other) = builds("Old", "H", "E");
    let elsewhere = alt.replace("package app", "package z");
    let elsewhere_other = other.replace("package app", "package z");
    let types = "package z\ntype H struct{}\ntype E struct{}\nfunc (Old) M() {}\n";
    let other_method = source("func (Old) N() {}\n");
    let no_alias = source("");
    check(&[
        row(
            "another method",
            &[
                ("app/app.go", &other_method),
                ("app/alt.go", &alt),
                ("app/other.go", &other),
            ],
            "s.h.M",
            Q_M,
        ),
        row(
            "another package",
            &[
                ("app/app.go", &no_alias),
                ("z/z.go", types),
                ("z/alt.go", &elsewhere),
                ("z/other.go", &elsewhere_other),
            ],
            "s.h.M",
            Q_M,
        ),
    ]);
}

#[test]
fn control_aliases_that_do_not_declare_the_selector() {
    for (name, declaration) in [
        ("alias without a method", "type Old = H"),
        ("another method", "type Old = H\nfunc (Old) N() {}"),
        (
            "unrelated alias",
            "type T struct{}\ntype Old = T\nfunc (Old) M() {}",
        ),
        ("defined type", "type Old H\nfunc (Old) M() {}"),
    ] {
        let source = app(&format!("{HQ}{declaration}\n{CALL}"));
        check(&[row(name, &[("app/app.go", &source)], "s.h.M", Q_M)]);
    }
}

#[test]
fn a_build_can_change_the_binding_of_an_embed() {
    let builtin = [
        (
            "app/app.go",
            "package app\ntype Deep struct{}\nfunc (Deep) Error() string { return \"deep\" }\ntype Mid struct{ Deep }\ntype H struct{ error; Mid }\ntype S struct{ h H }\nfunc (s *S) F() string { return s.h.Error() }\nfunc typed(h H) string { return h.Error() }\n",
        ),
        ("app/error.go", "//go:build myerror\n\npackage app\ntype error int\n"),
    ];
    let rebinding = [
        (
            "app/app.go",
            "package app\nimport . \"example.test/r/support\"\nimport \"example.test/r/q\"\nvar _ = Exported\ntype Mid struct{ *q.D }\ntype H struct{ Near; Mid }\ntype In struct{ h H }\ntype S struct{ in In }\nfunc (s *S) F() { s.in.h.M() }\n",
        ),
        ("app/near.go", "//go:build alt\n\npackage app\ntype Near struct{}\n"),
        ("support/support.go", "package support\nconst Exported = 0\n"),
        (
            "support/near.go",
            "//go:build !alt\n\npackage support\ntype Near struct{}\nfunc (Near) M() {}\n",
        ),
    ];
    let stable = app(&format!(
        "type Near struct{{ *q.D }}\ntype H struct{{ Mid }}\ntype S struct{{ h H }}\n{CALL}"
    ));
    let split = [
        ("app/app.go", stable.as_str()),
        (
            "app/mid.go",
            "//go:build alt\n\npackage app\ntype Mid struct{ Near }\n",
        ),
        (
            "app/mid_other.go",
            "//go:build !alt\n\npackage app\ntype Mid struct{ Near }\n",
        ),
    ];
    let tagged_caller = [
        (
            "app/app.go",
            "//go:build fast || alternate\n\npackage app\nfunc (s *S) F() { s.h.M() }\n",
        ),
        (
            "app/host.go",
            "//go:build fast || alternate || extra\n\npackage app\ntype H struct{ Mid }\ntype S struct{ h H }\n",
        ),
        (
            "app/fast.go",
            "//go:build fast\n\npackage app\nimport \"example.test/r/q\"\ntype Mid struct{ *q.D }\n",
        ),
        (
            "app/alternate.go",
            "//go:build !fast && alternate\n\npackage app\nimport \"example.test/r/q\"\ntype Mid struct{ *q.D }\n",
        ),
    ];
    check(&[
        row(
            "predeclared type, field",
            &builtin,
            "s.h.Error",
            "name_only/r6_single_owner app/app.go:3 [receiver_base_method]",
        ),
        row(
            "predeclared type, parameter",
            &builtin,
            "h.Error",
            "name_only/embedded_promotion app/app.go:3 [receiver_base_method]",
        ),
        row(
            "dot-imported embed, field path",
            &rebinding,
            "s.in.h.M",
            METHOD,
        ),
        row("same embed shape in every build", &split, "s.h.M", Q_M),
        row(
            "tagged caller with a package-local embed",
            &tagged_caller,
            "s.h.M",
            Q_M,
        ),
    ]);
}

/// The alias between the field and its struct is in a build-tagged file of a package that a
/// review did not load whole: the method is certain, the name of the type is not.
#[test]
fn an_alias_that_one_build_declares_withholds_the_type() {
    let app = "//go:build linux\n\npackage app\n\nfunc (s *S) F() { s.h.M() }\n";
    let alias = "//go:build linux\n\npackage app\n\nimport \"example.test/r/p\"\n\ntype A = p.H\n";
    let s = "package app\n\ntype S struct{ h A }\n";
    let p = "package p\n\nimport \"example.test/r/q\"\n\ntype H struct{ *q.D }\n";
    let files = ["app/app.go", "app/s.go", "app/alias.go", "p/p.go", "q/q.go"];
    for (unloaded, expected) in [
        (false, Q_M),
        (true, "drop MultiOwnerCollision [receiver_base_build]"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        write_files(temp.path(), &[GO_MOD, Q, W]);
        write_files(
            temp.path(),
            &[
                (files[0], app),
                (files[1], s),
                (files[2], alias),
                (files[3], p),
            ],
        );
        if unloaded {
            write_files(temp.path(), &[("app/other.go", "package app\n")]);
        }
        vet(temp.path());
        let opts = ReviewOptions::new(temp.path());
        let inputs = load_review_inputs(&opts, &diff(&files)).unwrap();
        let built = build_context(&inputs, &opts).unwrap();
        let found = said(&built.ctx.cpg.call_graph, files[0], "s.h.M");
        assert_eq!(found, expected, "unloaded sibling: {unloaded}");
    }
}

/// A call the rule does not make certain keeps the answer it had.
#[test]
fn control_a_promoted_method_that_is_not_proved_keeps_the_outcome() {
    let direct = app(&format!("{HQ}{CALL}"));
    let split = "package app\n\ntype S struct{ h H }\n\nfunc (s *S) F() { s.h.M() }\n";
    let once = app("type H struct{ *q.D }\n");
    let other_build = format!("//go:build !linux\n\n{once}");
    let block = app(&format!(
        "{HQ}type T struct{{ h H }}\n\nfunc (s *S) F() {{\n\t{{\n\t\ts := T{{}}\n\t\ts.h.M()\n\t}}\n}}\n"
    ));
    let field = app(
        "type H struct {\n\t*q.D\n\tM func()\n}\n\ntype S struct{ h H }\n\nfunc (s *S) F() { s.h.M() }\n",
    );
    let generic = app(
        "type H[T any] struct{ *q.D }\n\ntype S struct{ h H[int] }\n\nfunc (s *S) F() { s.h.M() }\n",
    );
    let generic_embed = "package app

type G[T any] struct{}

func (*G[T]) M() {}

type H struct{ *G[int] }

type S struct{ h H }

func (s *S) F() { s.h.M() }
";
    // Only the test build declares `M` on `H` itself; the embed supplies it elsewhere.
    let own = "package app\n\nfunc (H) M() {}\n";
    let d = "package q\n\ntype D struct{}\n\nfunc (*D) Same() {}\n\ntype E struct{}\n";
    let m = "package q\n\nfunc (*D) M() {}\n";
    let m_other = format!("//go:build !linux\n\n{m}");
    let hooked = app(
        "type Hook func()\n\ntype Mid struct{ *q.D }\n\ntype H struct {\n\tMid\n\tHook\n}\n\ntype S struct{ h H }\n",
    );
    let test = "package app\n\nfunc (Hook) M() {}\n\nfunc (s *S) F() { s.h.M() }\n";
    let promoted_field = app(&format!(
        "{HQ}type Base struct{{ T H }}\n\ntype R struct{{ Base }}\n\nfunc (r *R) P() {{ r.T.M() }}\n"
    ));
    let elsewhere = app(&format!(
        "{HQ}var pv S\n\nfunc get() *S {{ return nil }}\n\nfunc (s *S) L() {{\n\tvar l S\n\tl.h.M()\n}}\n\nfunc (s *S) V() {{ pv.h.M() }}\n\nfunc (s *S) G() {{ get().h.M() }}\n\nfunc (s *S) E(hs []H) {{ hs[0].M() }}\n\ntype Hs []H\n\nfunc (s *S) N(named Hs) {{ named[0].M() }}\n"
    ));
    check(&[
        row(
            "a type per build",
            &[
                ("app/app.go", split),
                ("app/h_linux.go", &once),
                ("app/h_other.go", &other_build),
            ],
            "s.h.M",
            "drop MultiOwnerCollision [receiver_base_owner]",
        ),
        row("another variable", &[("app/app.go", &block)], "s.h.M", Q_M),
        row("a func field", &[("app/app.go", &field)], "s.h.M", METHOD),
        row(
            "a generic type",
            &[("app/app.go", &generic)],
            "s.h.M",
            "drop MultiOwnerCollision [receiver_base_field_type]",
        ),
        row(
            "a generic embed",
            &[("app/app.go", generic_embed)],
            "s.h.M",
            "name_only/r6_single_owner app/app.go:5 [receiver_base_method]",
        ),
        Row {
            missing: Some("app/other.go"),
            ..row(
                "a file that is not loaded",
                &[("app/app.go", &direct), ("app/other.go", "package app\n")],
                "s.h.M",
                METHOD,
            )
        },
        row(
            "a method of the embed per build",
            &[
                ("app/app.go", &direct),
                ("q/q.go", d),
                ("q/m_linux.go", m),
                ("q/m_other.go", &m_other),
            ],
            "s.h.M",
            METHOD,
        ),
        row(
            "a test method of the type",
            &[("app/app.go", &direct), ("app/h_test.go", own)],
            "s.h.M",
            METHOD,
        ),
        Row {
            file: "app/app_test.go",
            ..row(
                "a test method on the way",
                &[("app/app.go", &hooked), ("app/app_test.go", test)],
                "s.h.M",
                "name_only/r6_single_owner app/app_test.go:3 [receiver_base_method]",
            )
        },
        row(
            "a promoted field",
            &[("app/app.go", &promoted_field)],
            "r.T.M",
            Q_M,
        ),
        row("a local", &[("app/app.go", &elsewhere)], "l.h.M", Q_M),
        row(
            "a package variable",
            &[("app/app.go", &elsewhere)],
            "pv.h.M",
            Q_M,
        ),
        row("a result", &[("app/app.go", &elsewhere)], "get().h.M", Q_M),
        row("an element", &[("app/app.go", &elsewhere)], "hs[0].M", Q_M),
        row(
            "an element of a named collection",
            &[("app/app.go", &elsewhere)],
            "named[0].M",
            Q_M,
        ),
    ]);
}

/// The stored site of `s.h.M`, as the calls and the callers of the graph hold it.
fn stored(root: &Path, files: &[&str], scoped: bool, cache: Option<&Path>) -> Vec<String> {
    let mut opts = ReviewOptions::new(root);
    opts.scoped_cpg = scoped;
    opts.cache_dir = cache.map(Path::to_path_buf);
    let inputs = load_review_inputs(&opts, &diff(files)).unwrap();
    let built = build_context(&inputs, &opts).unwrap();
    let cg = &built.ctx.cpg.call_graph;
    let ours = |site: &&CallSite| {
        site.caller.file == "app/app.go" && site.qualifier.as_deref() == Some("s.h")
    };
    let calls = cg.calls.values().flatten().filter(ours);
    let callers = cg.callers.get("M").into_iter().flatten().filter(ours);
    let held = |place: &str, site: &CallSite| {
        format!(
            "{place}: {:?} {:?} {:?} {}",
            site.receiver_type,
            site.receiver_owner_identity
                .as_ref()
                .map(|owner| format!("{}.{}", owner.package_dir, owner.name)),
            site.receiver_recovery,
            outcome_of(cg, site)
        )
    };
    let found: Vec<String> = calls
        .map(|site| held("calls", site))
        .chain(callers.map(|site| held("callers", site)))
        .collect();
    assert_eq!(found.len(), 2, "{found:?}");
    found
}

/// Each step edits the files that supply the method, the caller's file stays cached.
fn promoted_field_cache_steps() {
    let temp = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let caller = "package app\n\ntype S struct{ h H }\n\nfunc (s *S) F() { s.h.M() }\n";
    write_files(temp.path(), &[GO_MOD, Q, W, ("app/app.go", caller)]);
    let files = [
        "app/app.go",
        "app/h.go",
        "app/own.go",
        "app/h_other.go",
        "q/q.go",
    ];
    let h = |build: &str, embed: &str| {
        format!(
            "{build}package app\n\nimport \"example.test/r/q\"\n\ntype H struct{{ *q.{embed} }}\n"
        )
    };
    let empty = "package app\n".to_string();
    let typed = |outcome: &str| format!("Some(\"H\") Some(\"app.H\") Some(FieldTyped) {outcome}");
    let d = (h("", "D"), empty.clone(), empty.clone(), typed(Q_M));
    let own_m = "package app\n\nfunc (H) M() {}\n".to_string();
    let twice = (
        h("//go:build linux\n\n", "D"),
        empty.clone(),
        h("//go:build !linux\n\n", "D"),
        format!("None None None {AMBIGUOUS}"),
    );
    let steps = [
        ("start", d.clone()),
        (
            "an own method",
            (
                h("", "D"),
                own_m,
                empty.clone(),
                typed("exact/field_typed app/own.go:3"),
            ),
        ),
        ("without it", d.clone()),
        (
            "another embed",
            (
                h("", "E"),
                empty.clone(),
                empty.clone(),
                typed("exact/embedded_promotion q/q.go:11"),
            ),
        ),
        ("the embed back", d.clone()),
        ("a second declaration", twice),
        ("one declaration", d),
    ];
    for (step, (h_file, own, other, expected)) in steps {
        write_files(
            temp.path(),
            &[(files[1], &h_file), (files[2], &own), (files[3], &other)],
        );
        let cold = stored(temp.path(), &files, false, None);
        let expected = ["calls", "callers"].map(|place| format!("{place}: {expected}"));
        assert_eq!(cold, expected, "{step}");
        for pass in ["partial hit", "hit"] {
            let warm = stored(temp.path(), &files, false, Some(cache.path()));
            assert_eq!(warm, cold, "{step}, {pass}");
        }
    }
}

#[test]
fn a_partial_hit_types_the_promoted_field_as_a_cold_build() {
    const CHILD: &str = "PRISM_TEST_PROMOTED_FIELD_CACHE";
    if std::env::var_os(CHILD).is_some() {
        return promoted_field_cache_steps();
    }
    let module = module_path!().split_once("::").unwrap().1;
    let name = format!("{module}::a_partial_hit_types_the_promoted_field_as_a_cold_build");
    for threads in ["1", "4"] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--nocapture"])
            .env("RAYON_NUM_THREADS", threads)
            .env(CHILD, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{threads} threads: {said}");
        let ran = String::from_utf8_lossy(&output.stdout);
        assert!(ran.contains("1 passed"), "{ran}");
        // Every step after the first one starts from the cache of the step before.
        assert_eq!(said.matches("CPG cache partial hit").count(), 6, "{said}");
    }
}
