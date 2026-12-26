//! The method receiver as the base of a field chain, `s.repo.Find()` (#1088, slice 4b).
//!
//! RED rows fail without the rule; a test named `control_` passes there too and must stay.

use super::route_review_tests::diff;
use super::route_tests::edges;
use super::tests::{load_graph, write_files};
use crate::api::{build_context, load_review_inputs, ReviewOptions};
use crate::call_graph::CallGraph;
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
        let said = if let Some(drop) = outcome.drop.filter(|_| targets.is_empty()) {
            format!("drop {drop:?}")
        } else {
            let edges: Vec<_> = targets.iter().map(|(g, t)| format!("{g} {t}")).collect();
            edges.join(";")
        };
        let key = format!("{}:{} {}", row[0], row[1], row[2]);
        expected.push(format!("{key}: {}", row[4]));
        actual.push(format!("{key}: {said}"));
    }
    (expected, actual)
}

#[test]
fn a_field_chain_on_the_receiver_has_the_declared_type_of_the_field() {
    let (expected, actual) = table("RED");
    assert_eq!(expected.len(), 20);
    assert_eq!(actual, expected);
}

/// Shadowed receivers, promoted fields, aliases, generic receivers, three hops, types declared
/// per platform, chains on the name of a type switch and everything else that is no field chain on
/// the receiver.
#[test]
fn control_every_other_call_keeps_its_outcome() {
    let (expected, actual) = table("STAY");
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
fn a_field_promoted_from_another_package_is_withheld_and_its_spelled_hop_is_proved() {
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
    assert!(exact(&found).is_empty(), "{found:?}");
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
